//! CPU-only X11 transport for WarpUI scenes. The shared glyph rasterizer,
//! texture coordinates, layer order and clipping follow the wgpu pipelines.
//! Unsupported effects return to wgpu before the pending frame is published.
use std::sync::Arc;

use anyhow::{Result, anyhow, ensure};
use pathfinder_color::ColorU;
use pathfinder_geometry::{rect::RectF, vector::Vector2F};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::xproto::{ConnectionExt, CreateGCAux, ImageFormat, ImageOrder, VisualClass},
    rust_connection::RustConnection,
};

use crate::{
    Scene,
    fonts::{self, SubpixelAlignment},
    rendering::{CornerRadius, GlyphCache, GlyphConfig},
    scene::{GlyphFade, Rect},
};

// Limit client and server allocations independently of the X server's limits.
// Larger windows are handled by the ordinary renderer.
pub(crate) const MAX_SIDE: u32 = 8192;
const MAX_PIXELS: usize = 12 * 1024 * 1024;

fn checked_area(w: u32, h: u32) -> Option<usize> {
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return None;
    }
    (w as usize)
        .checked_mul(h as usize)
        .filter(|&n| n <= MAX_PIXELS)
}

pub(crate) struct Renderer {
    connection: RustConnection,
    drawable: u32,
    gc: u32,
    depth: u8,
    pixmap: Option<u32>,
    frame: Frame,
    glyphs: GlyphCache<Option<Atlas>>,
    // Keep the owner alive until the dedicated connection has been closed.
    window: Arc<Window>,
}

impl Renderer {
    pub(crate) fn new(window: Arc<Window>) -> Result<Self> {
        let drawable = match window.window_handle()?.as_raw() {
            RawWindowHandle::Xlib(h) => u32::try_from(h.window)?,
            RawWindowHandle::Xcb(h) => h.window.get(),
            _ => return Err(anyhow!("expected X11 window")),
        };
        let display =
            super::super::linux::unix_display().ok_or_else(|| anyhow!("local X11 required"))?;
        let (connection, _) = RustConnection::connect(Some(&display))?;
        let geometry = connection.get_geometry(drawable)?.reply()?;
        let depth = geometry.depth;
        let attributes = connection.get_window_attributes(drawable)?.reply()?;
        let setup = connection.setup();
        ensure!(matches!(depth, 24 | 32) && setup.image_byte_order == ImageOrder::LSB_FIRST);
        ensure!(
            setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == depth && f.bits_per_pixel == 32 && f.scanline_pad == 32)
        );
        let compatible = setup
            .roots
            .iter()
            .filter(|s| s.root == geometry.root)
            .flat_map(|s| &s.allowed_depths)
            .filter(|d| d.depth == depth)
            .flat_map(|d| &d.visuals)
            .any(|v| {
                v.visual_id == attributes.visual
                    && v.class == VisualClass::TRUE_COLOR
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            });
        ensure!(compatible);
        let gc = connection.generate_id()?;
        connection
            .create_gc(gc, drawable, &CreateGCAux::new().graphics_exposures(0))?
            .check()?;
        Ok(Self {
            connection,
            drawable,
            gc,
            depth,
            pixmap: None,
            frame: Frame::default(),
            glyphs: GlyphCache::new(GlyphConfig::default()),
            window,
        })
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if (width as usize, height as usize) == (self.frame.width, self.frame.height) {
            return Ok(());
        }
        let area =
            checked_area(width, height).ok_or_else(|| anyhow!("unsupported drawable size"))?;
        let mut data = Vec::new();
        data.try_reserve_exact(area)?;
        data.resize(area, [0; 4]);
        let pixmap = self.connection.generate_id()?;
        self.connection
            .create_pixmap(
                self.depth,
                pixmap,
                self.drawable,
                width as u16,
                height as u16,
            )?
            .check()?;
        if let Some(old) = self.pixmap.replace(pixmap) {
            self.connection.free_pixmap(old)?.check()?;
        }
        self.frame = Frame {
            data,
            width: width as usize,
            height: height as usize,
        };
        Ok(())
    }

    fn present(&self) -> Result<()> {
        let x = &self.connection;
        let pixmap = self
            .pixmap
            .ok_or_else(|| anyhow!("missing drawing surface"))?;
        let Frame {
            width,
            height,
            ref data,
        } = self.frame;
        // Allow for PutImage and BIG-REQUESTS headers. Batch to a private
        // pixmap and check every upload before one atomic CopyArea.
        let budget = x
            .maximum_request_bytes()
            .min(1024 * 1024)
            .saturating_sub(32);
        let rows = budget / (width * 4);
        ensure!(rows > 0);
        let mut uploads = Vec::new();
        for (index, strip) in data.chunks(width * rows).enumerate() {
            uploads.push(x.put_image(
                ImageFormat::Z_PIXMAP,
                pixmap,
                self.gc,
                width as u16,
                (strip.len() / width) as u16,
                0,
                (index * rows) as i16,
                0,
                self.depth,
                bytemuck::cast_slice(strip),
            )?);
        }
        // The last request supplies a sequence barrier for earlier cookies.
        for request in uploads.into_iter().rev() {
            request.check()?;
        }
        self.window.pre_present_notify();
        x.copy_area(
            pixmap,
            self.drawable,
            self.gc,
            0,
            0,
            0,
            0,
            width as u16,
            height as u16,
        )?
        .check()?;
        Ok(())
    }

    pub(crate) fn render(
        &mut self,
        scene: &Scene,
        fonts: &fonts::Cache,
        size: Vector2F,
    ) -> Result<()> {
        if size.x() <= 0. || size.y() <= 0. {
            return Ok(());
        }
        self.resize(size.x() as u32, size.y() as u32)?;
        self.frame.data.fill([0; 4]);
        self.glyphs.update_config(&scene.rendering_config().glyphs);
        let scale = scene.scale_factor();
        let viewport = RectF::new(Vector2F::zero(), size);
        for layer in scene.layers() {
            let clip = match layer.clip_bounds {
                Some(clip) => match (clip * scale).intersection(viewport) {
                    Some(visible) => visible,
                    None => continue,
                },
                None => viewport,
            };
            let clip = [clip.origin_x(), clip.origin_y(), clip.max_x(), clip.max_y()]
                .map(|c| c.round() as usize);
            for rect in &layer.rects {
                self.frame.rectangle(clip, rect, scale)?;
            }
            for image in &layer.images {
                let bounds = image.bounds * scale;
                let corners = corners(image.corner_radius, bounds, scale);
                let texture = Texture::image(
                    image.asset.rgba_bytes(),
                    image.asset.width(),
                    image.asset.height(),
                )?;
                self.frame.paint(
                    clip,
                    bounds,
                    texture,
                    Ink::Image((image.opacity * 255.) as u8, corners),
                );
            }
            for icon in &layer.icons {
                let texture = Texture::image(
                    icon.asset.rgba_bytes(),
                    icon.asset.width(),
                    icon.asset.height(),
                )?;
                self.frame
                    .paint(clip, icon.bounds * scale, texture, Ink::Icon(icon.color));
            }
            for glyph in &layer.glyphs {
                self.glyphs.bound_immediate_cache();
                let position = glyph.position * scale;
                let alignment = SubpixelAlignment::new(position);
                let Some(offset) = self.glyphs.get(
                    glyph.glyph_key,
                    scale,
                    alignment,
                    &|side| Atlas::new(side as usize),
                    &|region, raster, atlas| {
                        let r = region.pixel_region;
                        if !atlas.as_mut().is_some_and(|page| {
                            page.insert(
                                [r.origin_x() as usize, r.origin_y() as usize],
                                [r.width() as usize, r.height() as usize],
                                &raster.canvas.pixels,
                            )
                        }) {
                            *atlas = None;
                        }
                    },
                    &|key, scale, config| fonts.glyph_raster_bounds(key, scale, config),
                    &|key, scale, alignment, config, format| {
                        fonts.rasterized_glyph(key, scale, alignment, config, format)
                    },
                )?
                else {
                    continue;
                };
                let atlas = self
                    .glyphs
                    .texture(&offset.texture_id)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| anyhow!("invalid glyph page"))?;
                let region = offset.allocated_region.pixel_region;
                let mut origin = position - alignment.to_offset() + offset.raster_bounds.origin();
                origin.set_y(origin.y().floor());
                let bounds = RectF::new(origin, region.size().to_f32());
                let texture = Texture {
                    bytes: &atlas.bytes,
                    stride: atlas.side,
                    height: atlas.side,
                    offset: [region.origin_x() as f32, region.origin_y() as f32],
                    size: [region.width() as f32, region.height() as f32],
                };
                let fade = glyph
                    .fade
                    .map(|GlyphFade::Horizontal { start, end }| (start * scale, end * scale));
                self.frame.paint(
                    clip,
                    bounds,
                    texture,
                    Ink::Glyph(glyph.color, offset.is_emoji, fade),
                );
            }
        }
        self.present()
    }
}

// Pixel values are premultiplied BGRA, as expected by 32-bit X11 visuals.
type Pixel = [u8; 4];

#[derive(Default)]
struct Frame {
    data: Vec<Pixel>,
    width: usize,
    height: usize,
}

struct Atlas {
    bytes: Vec<u8>,
    side: usize,
}

impl Atlas {
    fn new(side: usize) -> Option<Self> {
        if !(1..=1024).contains(&side) {
            return None;
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(side * side * 4).ok()?;
        bytes.resize(side * side * 4, 0);
        Some(Self { bytes, side })
    }

    fn insert(&mut self, [x, y]: [usize; 2], [w, h]: [usize; 2], rgba: &[u8]) -> bool {
        if w == 0
            || h == 0
            || w > self.side
            || h > self.side
            || x > self.side - w
            || y > self.side - h
            || rgba.len() != w * h * 4
        {
            return false;
        }
        for (row, pixels) in rgba.chunks_exact(w * 4).enumerate() {
            let start = ((y + row) * self.side + x) * 4;
            self.bytes[start..start + w * 4].copy_from_slice(pixels);
        }
        true
    }
}

struct Texture<'a> {
    bytes: &'a [u8],
    stride: usize,
    height: usize,
    offset: [f32; 2],
    size: [f32; 2],
}

impl<'a> Texture<'a> {
    fn image(bytes: &'a [u8], w: u32, h: u32) -> Result<Self> {
        ensure!(checked_area(w, h).is_some_and(|area| area * 4 == bytes.len()));
        Ok(Self {
            bytes,
            stride: w as usize,
            height: h as usize,
            offset: [0.; 2],
            size: [w as f32, h as f32],
        })
    }

    #[inline]
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (self.offset[0] + self.size[0] * u - 0.5).clamp(0., (self.stride - 1) as f32);
        let y = (self.offset[1] + self.size[1] * v - 0.5).clamp(0., (self.height - 1) as f32);
        let (i, j) = (x as usize, y as usize);
        let next = (i + 1).min(self.stride - 1);
        let top = j * self.stride;
        let bottom = (j + 1).min(self.height - 1) * self.stride;
        let (dx, dy) = (x - i as f32, y - j as f32);
        std::array::from_fn(|c| {
            let value = |p| self.bytes[p * 4 + c] as f32;
            let a = value(top + i) * (1. - dx) + value(top + next) * dx;
            let b = value(bottom + i) * (1. - dx) + value(bottom + next) * dx;
            a * (1. - dy) + b * dy
        })
    }
}

// Same quadrant convention and signed rounded-box distance as rect_shader.wgsl.
fn corners(r: crate::scene::CornerRadius, b: RectF, scale: f32) -> [f32; 4] {
    let r = CornerRadius::from_ui_corner_radius(r, scale, b.width().min(b.height()));
    [r.top_left, r.top_right, r.bottom_left, r.bottom_right]
}

#[inline]
fn distance(x: f32, y: f32, r: f32) -> f32 {
    let (u, v) = (x + r, y + r);
    if u <= 0. || v <= 0. {
        return x.max(y);
    }
    (u * u + v * v).sqrt() - r
}

#[inline]
fn blend(dst: &mut Pixel, rgb: [f32; 3], opacity: f32) {
    let alpha = (opacity.clamp(0., 1.) * 255.).round() as u32;
    if alpha == 0 {
        return;
    }
    let [r, g, b] = rgb.map(|c| c.round() as u8);
    if alpha == 255 {
        *dst = [b, g, r, 255];
        return;
    }
    for (channel, source) in dst.iter_mut().zip([b, g, r, 255]) {
        *channel = ((source as u32 * alpha + *channel as u32 * (255 - alpha) + 127) / 255) as u8;
    }
}

enum Ink {
    Image(u8, [f32; 4]),
    Icon(ColorU),
    Glyph(ColorU, bool, Option<(f32, f32)>),
}

impl Frame {
    fn bounds(&self, clip: [usize; 4], b: RectF) -> [usize; 4] {
        // Scan at sample centers with top and left edges inclusive.
        let [x, y, right, bottom] =
            [b.origin_x(), b.origin_y(), b.max_x(), b.max_y()].map(|v| (v - 0.5).ceil() as usize);
        [
            x.max(clip[0]),
            y.max(clip[1]),
            right.min(clip[2]).min(self.width),
            bottom.min(clip[3]).min(self.height),
        ]
    }

    fn rectangle(&mut self, clip: [usize; 4], rect: &Rect, scale: f32) -> Result<()> {
        // Keep gradients, shadows and dashes on the full shader path.
        ensure!(rect.drop_shadow.is_none() && rect.border.dash.is_none());
        let bg = rect.background.start_color();
        let edge = rect.border.color.start_color();
        ensure!(rect.background.end_color() == bg && rect.border.color.end_color() == edge);
        let bounds = rect.bounds * scale;
        let [left, top, right, bottom] = self.bounds(clip, bounds);
        if right <= left || bottom <= top {
            return Ok(());
        }
        let [l, t, r, b] = [
            rect.border.left_width(),
            rect.border.top_width(),
            rect.border.right_width(),
            rect.border.bottom_width(),
        ]
        .map(|v| v * scale);
        let radii = corners(rect.corner_radius, bounds, scale);
        let half = bounds.size() * 0.5;
        let center = bounds.origin() + half;
        let plain = radii == [0.; 4] && ([l, t, r, b] == [0.; 4] || edge.a == 0);
        for y in top..bottom {
            let row = &mut self.data[y * self.width + left..y * self.width + right];
            if plain && bg.a == 255 {
                row.fill([bg.b, bg.g, bg.r, 255]);
                continue;
            }
            let dy = y as f32 + 0.5 - center.y();
            let vy = dy.abs() - half.y();
            let vertical = if dy >= 0. { b } else { t };
            for (i, pixel) in row.iter_mut().enumerate() {
                let dx = (left + i) as f32 + 0.5 - center.x();
                let vx = dx.abs() - half.x();
                let radius = radii[(dx >= 0.) as usize + 2 * (dy >= 0.) as usize];
                let outer = distance(vx, vy, radius);
                let coverage = if radius > 0. {
                    (0.5 - outer).clamp(0., 1.)
                } else {
                    1.
                };
                let horizontal = if dx >= 0. { r } else { l };
                let inner = distance(vx + horizontal, vy + vertical, (radius - vertical).max(0.));
                let a = if inner > outer {
                    (inner + 0.5).clamp(0., 1.) * edge.a as f32 / 255.
                } else {
                    0.
                };
                let fill = bg.a as f32 / 255. * (1. - a);
                let alpha = a + fill;
                if alpha > 0. {
                    let component = |x: u8, y: u8| (x as f32 * a + y as f32 * fill) / alpha;
                    blend(
                        pixel,
                        [
                            component(edge.r, bg.r),
                            component(edge.g, bg.g),
                            component(edge.b, bg.b),
                        ],
                        coverage * alpha,
                    );
                }
            }
        }
        Ok(())
    }

    fn paint(&mut self, clip: [usize; 4], bounds: RectF, texture: Texture<'_>, ink: Ink) {
        let [left, top, right, bottom] = self.bounds(clip, bounds);
        if right <= left || bottom <= top {
            return;
        }
        let x0 = bounds.origin_x().max(0.);
        let y0 = bounds.origin_y().max(0.);
        let half_width = (bounds.max_x().min(self.width as f32) - x0) * 0.5;
        let half_height = (bounds.max_y().min(self.height as f32) - y0) * 0.5;
        for y in top..bottom {
            let cy = y as f32 + 0.5;
            let v = (cy - bounds.origin_y()) / bounds.height();
            for x in left..right {
                let cx = x as f32 + 0.5;
                let u = (cx - bounds.origin_x()) / bounds.width();
                let [r, g, b, a] = texture.sample(u, v);
                let pixel = &mut self.data[y * self.width + x];
                match ink {
                    Ink::Image(opacity, radii) => {
                        let dx = cx - x0 - half_width;
                        let dy = cy - y0 - half_height;
                        let radius = radii[(dx >= 0.) as usize + 2 * (dy >= 0.) as usize];
                        let coverage = if radius > 0. {
                            (0.5 - distance(dx.abs() - half_width, dy.abs() - half_height, radius))
                                .clamp(0., 1.)
                        } else {
                            1.
                        };
                        blend(
                            pixel,
                            [r, g, b],
                            a * opacity as f32 / (255. * 255.) * coverage,
                        );
                    }
                    Ink::Icon(c) => blend(
                        pixel,
                        [c.r as f32, c.g as f32, c.b as f32],
                        r * c.a as f32 / (255. * 255.),
                    ),
                    Ink::Glyph(c, emoji, fade) => {
                        let fade = fade.map_or(1., |(start, end)| {
                            ((end - cx) / (end - start)).clamp(0., 1.)
                        });
                        if emoji {
                            blend(pixel, [r, g, b], a / 255. * fade);
                        } else {
                            let rgb = [c.r as f32, c.g as f32, c.b as f32];
                            let k = (rgb[0] * 0.30 + rgb[1] * 0.59 + rgb[2] * 0.11) / 255.;
                            let mask = r / 255.;
                            let contrast = mask * (1. + k) / (1. + mask * k);
                            blend(pixel, rgb, c.a as f32 / 255. * contrast * fade);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_uploads_validate_both_dimensions_and_the_whole_input() {
        assert_eq!(checked_area(1120, 720), Some(806400));
        for (w, h) in [
            (0, 1),
            (1, 0),
            (8193, 1),
            (1, 8193),
            (8192, 8192),
            (u32::MAX, u32::MAX),
        ] {
            assert_eq!(checked_area(w, h), None);
        }
        assert!(Texture::image(&[0; 7], 1, 2).is_err());
        let mut page = Atlas::new(4).unwrap();
        assert!(!page.insert([0, 0], [2, 2], &[0; 15]));
        assert!(!page.insert([3, 3], [1, 2], &[0; 8]));
        assert!(!page.insert([usize::MAX, 0], [1, 1], &[1; 4]));
        assert!(!page.insert([0, 0], [usize::MAX, 1], &[0; 4]));
        assert!(page.insert([3, 3], [1, 1], &[7; 4]));
        assert_eq!(&page.bytes[60..], &[7; 4]);
    }

    #[test]
    fn alpha_blending_keeps_untouched_pixels_outside_the_clip() {
        let mut frame = Frame {
            width: 4,
            height: 2,
            data: vec![[0, 0, 0, 255]; 8],
        };
        let texture = Texture::image(&[255, 0, 0, 128], 1, 1).unwrap();
        let bounds = RectF::new(Vector2F::new(-1., -2.), Vector2F::new(6., 5.));
        frame.paint([1, 0, 3, 1], bounds, texture, Ink::Image(255, [0.; 4]));
        assert_eq!(frame.data[1], [0, 0, 128, 255]);
        assert_eq!(frame.data[2], frame.data[1]);
        assert_eq!(frame.data.iter().filter(|p| p[2] == 0).count(), 6);
    }
}
