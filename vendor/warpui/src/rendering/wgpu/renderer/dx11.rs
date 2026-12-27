//! Windows transport for the very same scene, glyph rasterizer, per-instance
//! layouts, and WGSL as the wgpu pipelines. No UI or file handling lives here.
use ferric_platform::d3d11::{Batch, Canvas, Texture, Unavailable};
use pathfinder_geometry::{rect::RectF, vector::Vector2F};
use warpui_core::rendering::{GPUBackend, GPUDeviceInfo, GPUDeviceType};

use super::{
    glyph::shaders::GlyphInstanceData,
    image::shaders::{ColorModifier, ImageInstanceData},
    rect,
};
use crate::{
    Scene,
    fonts::{self, SubpixelAlignment},
    rendering::{
        CornerRadius, GlyphCache, GlyphConfig,
        atlas::TextureId,
        texture_cache::{TextureCache, TextureCacheIndex},
        wgpu::shader_types::RectData,
    },
    scene::GlyphFade,
};

type NativeTexture = Result<Texture, Unavailable>;

pub(crate) struct Renderer {
    glyphs: GlyphCache<NativeTexture>,
    images: TextureCache<NativeTexture>,
    canvas: Canvas,
}

enum Command {
    Clip([u32; 4]),
    Rect(usize, usize),
    Image(usize, TextureCacheIndex),
    Glyph(usize, usize, TextureId),
}

impl Renderer {
    pub(crate) fn new(canvas: Canvas) -> Self {
        Self {
            canvas,
            images: TextureCache::new(),
            glyphs: GlyphCache::new(GlyphConfig::default()),
        }
    }

    pub(crate) fn idle(&mut self) {
        self.canvas.idle();
    }

    pub(crate) fn info(&self) -> GPUDeviceInfo {
        GPUDeviceInfo {
            device_type: GPUDeviceType::IntegratedGpu,
            device_name: self.canvas.device_name().to_owned(),
            driver_name: String::new(),
            driver_info: String::new(),
            backend: GPUBackend::Dx11,
        }
    }

    pub(crate) fn render(
        &mut self,
        scene: &Scene,
        fonts: &fonts::Cache,
        window: &winit::window::Window,
        size: Vector2F,
    ) -> Result<bool, Unavailable> {
        if size.x() <= 0. || size.y() <= 0. {
            return Ok(false);
        }
        let canvas = &mut self.canvas;
        canvas.begin([size.x() as u32, size.y() as u32])?;
        let scale = scene.scale_factor();
        let viewport = RectF::new(Vector2F::zero(), size);
        let mut draws = Vec::new();
        let mut rects = Vec::new();
        let mut images = Vec::new();
        let mut glyphs = Vec::new();
        self.glyphs.update_config(&scene.rendering_config().glyphs);

        for layer in scene.layers() {
            let bounds = match layer.clip_bounds {
                Some(clip) => match (clip * scale).intersection(viewport) {
                    Some(intersection) => intersection,
                    None => continue,
                },
                None => viewport,
            };
            let clip = [
                bounds.origin_x(),
                bounds.origin_y(),
                bounds.max_x(),
                bounds.max_y(),
            ]
            .map(|v| v.round() as u32);
            if clip[0] >= clip[2] || clip[1] >= clip[3] {
                continue;
            }
            draws.push(Command::Clip(clip));
            if !layer.rects.is_empty() {
                let start = rects.len();
                rect::Pipeline::append_instances(layer, scene, &mut rects);
                draws.push(Command::Rect(start, rects.len() - start));
            }

            let mut image_instance = |asset, instance| {
                let (id, _) = self.images.get_or_insert_by_asset(asset, |a| {
                    canvas.texture([a.width(), a.height()], Some(a.rgba_bytes()))
                });
                draws.push(Command::Image(images.len(), id));
                images.push(instance);
            };
            for image in &layer.images {
                let bounds = image.bounds * scale;
                image_instance(
                    &image.asset,
                    ImageInstanceData::new(
                        bounds,
                        ColorModifier::Image {
                            opacity: (image.opacity * 255.) as u8,
                        },
                        CornerRadius::from_ui_corner_radius(
                            image.corner_radius,
                            scale,
                            bounds.height().min(bounds.width()),
                        ),
                    ),
                );
            }
            for icon in &layer.icons {
                image_instance(
                    &icon.asset,
                    ImageInstanceData::new(
                        icon.bounds * scale,
                        ColorModifier::Icon { color: icon.color },
                        CornerRadius::default(),
                    ),
                );
            }
            for glyph in &layer.glyphs {
                let position = glyph.position * scale;
                let alignment = SubpixelAlignment::new(position);
                let Some(offset) = self
                    .glyphs
                    .get(
                        glyph.glyph_key,
                        scale,
                        alignment,
                        &|side| canvas.texture([side as u32; 2], None),
                        &|region, raster, texture| {
                            let r = region.pixel_region;
                            if let Ok(page) = texture
                                && canvas
                                    .write(
                                        page,
                                        [r.origin_x() as u32, r.origin_y() as u32],
                                        [r.width() as u32, r.height() as u32],
                                        &raster.canvas.pixels,
                                    )
                                    .is_err()
                            {
                                *texture = Err(Unavailable);
                            }
                        },
                        &|key, scale, config| fonts.glyph_raster_bounds(key, scale, config),
                        &|key, scale, alignment, config, format| {
                            fonts.rasterized_glyph(key, scale, alignment, config, format)
                        },
                    )
                    .map_err(|_| Unavailable)?
                else {
                    continue;
                };
                let (start, end) = match &glyph.fade {
                    None => (0., -1.),
                    Some(GlyphFade::Horizontal { start, end }) => (*start, *end),
                };
                // Combine only consecutive glyphs on a page to preserve coverage order.
                match draws.last_mut() {
                    Some(Command::Glyph(_, count, page)) if *page == offset.texture_id => {
                        *count += 1
                    }
                    _ => draws.push(Command::Glyph(glyphs.len(), 1, offset.texture_id)),
                }
                glyphs.push(GlyphInstanceData::new(
                    RectF::new(
                        position - alignment.to_offset() + offset.raster_bounds.origin(),
                        offset.allocated_region.pixel_region.size().to_f32(),
                    ),
                    offset.allocated_region.uv_region,
                    start * scale,
                    end * scale,
                    glyph.color,
                    offset.is_emoji,
                ));
            }
        }
        canvas.upload(
            Batch::Rect,
            size_of::<RectData>(),
            bytemuck::cast_slice(&rects),
        )?;
        canvas.upload(
            Batch::Image,
            size_of::<ImageInstanceData>(),
            bytemuck::cast_slice(&images),
        )?;
        canvas.upload(
            Batch::Glyph,
            size_of::<GlyphInstanceData>(),
            bytemuck::cast_slice(&glyphs),
        )?;
        for draw in draws {
            match draw {
                Command::Clip(clip) => canvas.clip(clip)?,
                Command::Rect(start, len) => canvas.draw(Batch::Rect, start, len, None)?,
                Command::Image(index, id) => {
                    let texture = self
                        .images
                        .get(id)
                        .ok_or(Unavailable)?
                        .as_ref()
                        .map_err(|_| Unavailable)?;
                    canvas.draw(Batch::Image, index, 1, Some(texture))?;
                }
                Command::Glyph(start, len, id) => {
                    let texture = self
                        .glyphs
                        .texture(&id)
                        .ok_or(Unavailable)?
                        .as_ref()
                        .map_err(|_| Unavailable)?;
                    canvas.draw(Batch::Glyph, start, len, Some(texture))?;
                }
            }
        }
        self.images.end_frame();
        window.pre_present_notify();
        canvas.present()
    }
}
