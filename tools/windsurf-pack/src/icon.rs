//! The launcher icon: taken from the game's .exe, or from a .png / .ico file.

use anyhow::{bail, Context, Result};
use image::{imageops::FilterType, RgbaImage};
use std::io::Cursor;
use std::path::Path;

/// Largest image of an .ico file.
fn from_ico(bytes: &[u8]) -> Result<RgbaImage> {
    let dir = ico::IconDir::read(Cursor::new(bytes))?;
    let best = dir
        .entries()
        .iter()
        .max_by_key(|e| (e.width() as u64 * e.height() as u64, e.bits_per_pixel()))
        .context("empty icon")?;
    let img = best.decode()?;
    RgbaImage::from_raw(img.width(), img.height(), img.rgba_data().to_vec()).context("bad icon image")
}

/// The first icon group of a Windows program.
pub fn from_exe(path: &Path) -> Result<RgbaImage> {
    let bytes = std::fs::read(path)?;
    let pe = pelite::PeFile::from_bytes(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let resources = pe.resources().map_err(|e| anyhow::anyhow!("no resources: {e}"))?;
    for icon in resources.icons() {
        let Ok((_, group)) = icon else { continue };
        let mut ico = Vec::new();
        if group.write(&mut ico).is_ok() {
            if let Ok(img) = from_ico(&ico) {
                return Ok(img);
            }
        }
    }
    bail!("the program has no icon")
}

pub fn from_file(path: &Path) -> Result<RgbaImage> {
    let bytes = std::fs::read(path)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "ico" => from_ico(&bytes),
        "exe" => from_exe(path),
        _ => Ok(image::load_from_memory(&bytes)?.to_rgba8()),
    }
}

/// A square PNG of `size` pixels, the icon centred on a transparent background.
pub fn png(img: &RgbaImage, size: u32) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let scale = size as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    // small icons (32x32) scale up blocky with smooth filters: keep their pixels sharp
    let filter = if scale >= 2.0 { FilterType::Nearest } else { FilterType::Lanczos3 };
    let resized = image::imageops::resize(img, nw, nh, filter);
    let mut canvas = RgbaImage::new(size, size);
    image::imageops::overlay(&mut canvas, &resized, ((size - nw) / 2) as i64, ((size - nh) / 2) as i64);
    let mut out = Vec::new();
    canvas.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok(out)
}

/// Width of a PNG, from its header.
pub fn png_width(bytes: &[u8]) -> Option<u32> {
    (bytes.len() > 24 && &bytes[1..4] == b"PNG").then(|| u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]))
}
