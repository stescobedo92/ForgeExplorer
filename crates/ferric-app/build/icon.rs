//! Lossless build-time packaging for the native Windows resource. Keep the
//! portable PNG-only ICO as the independent reference used by the smoke test.
use png::{BitDepth, ColorType, Decoder, Limits};
use std::{error::Error, io::Cursor};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// One BITMAPINFOHEADER, bottom-up 32-bit BGRA rows and the DWORD-aligned
// monochrome AND mask. Windows counts both planes in the DIB height.
fn dib(side: usize, png: &[u8]) -> Result<Vec<u8>> {
    if !(1..=64).contains(&side) {
        return Err("Invalid native icon size".into());
    }
    let mut reader =
        Decoder::new_with_limits(Cursor::new(png), Limits { bytes: 1024 * 1024 }).read_info()?;
    let info = reader.info();
    let n = side as u32;
    if info.width != n
        || info.height != n
        || info.bit_depth != BitDepth::Eight
        || info.color_type != ColorType::Rgba
        || info.animation_control.is_some()
        || reader.output_buffer_size() != Some(side * side * 4)
    {
        return Err("Unexpected native icon format".into());
    }
    let mut pixels = vec![0; side * side * 4];
    let frame = reader.next_frame(&mut pixels)?;
    if frame.buffer_size() != pixels.len() {
        return Err("Incomplete native icon frame".into());
    }
    reader.finish()?;
    let stride = side.div_ceil(32) * 4;
    let mut mask = vec![0u8; stride * side];
    let mut out = Vec::with_capacity(40 + pixels.len() + mask.len());
    for field in [40, n, n * 2, (32 << 16) | 1, 0, n * n * 4, 0, 0, 0, 0] {
        out.extend(field.to_le_bytes());
    }
    for (y, row) in pixels.chunks_exact(side * 4).rev().enumerate() {
        for (x, &[r, g, b, a]) in row.as_chunks::<4>().0.iter().enumerate() {
            out.extend([b, g, r, a]);
            if a == 0 {
                mask[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out.extend(mask);
    Ok(out)
}

/// Use DIB for the small HICONs frequently requested at launch. Keep the
/// large Explorer previews compressed. This code never runs in the product.
pub fn resource() -> Result<Vec<u8>> {
    macro_rules! frames {
        ($($n:literal),+) => {
            [$(($n, &include_bytes!(concat!("../../../assets/icons/png/", stringify!($n), ".png"))[..])),+]
        };
    }
    let frames = frames!(16, 24, 32, 48, 64, 128, 256);
    let mut directory = vec![0, 0, 1, 0, frames.len() as u8, 0];
    let mut payload = Vec::new();
    let start = directory.len() + frames.len() * 16;
    for (side, png) in frames {
        let offset = payload.len();
        if side <= 64 {
            payload.extend(dib(side, png)?);
        } else {
            payload.extend_from_slice(png);
        }
        let dimension = if side == 256 { 0 } else { u8::try_from(side)? };
        directory.extend([dimension, dimension, 0, 0, 1, 0, 32, 0]);
        directory.extend(u32::try_from(payload.len() - offset)?.to_le_bytes());
        directory.extend(u32::try_from(start + offset)?.to_le_bytes());
    }
    directory.extend(payload);
    Ok(directory)
}
