//! PNG encoding / decoding helpers shared by capture, save, copy and drag-out.

use std::path::Path;

use base64::Engine;
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage};

use crate::ipc::DragFiles;

/// Longest side of the drag-out cursor thumbnail, in pixels.
pub const DRAG_ICON_SIZE: u32 = 220;

const DATA_URL_PREFIX: &str = "data:image/png;base64,";

/// Encode an RgbaImage into PNG bytes.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
        .map_err(|e| format!("Failed to encode to PNG: {e}"))?;
    Ok(buf)
}

/// Convert an RgbaImage into a `data:image/png;base64,...` Data URL.
pub fn to_data_url(img: &RgbaImage) -> Result<String, String> {
    let png = encode_png(img)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Ok(format!("{DATA_URL_PREFIX}{b64}"))
}

/// Decode the base64 image the editor sends (with or without a `data:image/png;base64,` prefix).
pub fn decode_base64(b64: &str) -> Result<Vec<u8>, String> {
    let raw = b64.strip_prefix(DATA_URL_PREFIX).unwrap_or(b64);
    base64::engine::general_purpose::STANDARD
        .decode(raw.trim().as_bytes())
        .map_err(|e| format!("Failed to decode the image: {e}"))
}

/// Downscale image bytes so the longest side is at most `max` px (keeps aspect ratio) and re-encode as PNG.
pub fn thumbnail_png(bytes: &[u8], max: u32) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("Failed to load the image: {e}"))?;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.thumbnail(max, max)
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("Failed to encode the thumbnail: {e}"))?;
    Ok(buf.into_inner())
}

/// Write the full-resolution PNG and its drag thumbnail into `dir` as
/// `cheky-<stamp>.png` / `cheky-<stamp>-icon.png` (for drag-out S-03).
pub fn write_drag_files(dir: &Path, stamp: u128, png: &[u8]) -> Result<DragFiles, String> {
    let path = dir.join(format!("cheky-{stamp}.png"));
    let icon = dir.join(format!("cheky-{stamp}-icon.png"));
    // Build the thumbnail first so an undecodable image leaves no stray file behind.
    let thumb = thumbnail_png(png, DRAG_ICON_SIZE)?;
    std::fs::write(&path, png).map_err(|e| format!("Failed to write the temp file: {e}"))?;
    std::fs::write(&icon, thumb).map_err(|e| format!("Failed to write the drag thumbnail: {e}"))?;
    Ok(DragFiles {
        path: path.to_string_lossy().into_owned(),
        icon: icon.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgba};

    fn sample(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| Rgba([x as u8, y as u8, 128, 255]))
    }

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    /// A fresh, empty directory under the system temp dir.
    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cheky-core-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn png_round_trip_preserves_pixels() {
        let img = sample(17, 9);
        let png = encode_png(&img).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let back = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(back, img);
    }

    #[test]
    fn data_url_has_png_prefix_and_decodes() {
        let img = sample(4, 4);
        let url = to_data_url(&img).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        let bytes = decode_base64(&url).unwrap();
        assert_eq!(image::load_from_memory(&bytes).unwrap().to_rgba8(), img);
    }

    #[test]
    fn decode_accepts_bare_base64() {
        assert_eq!(decode_base64(&b64(b"hello")).unwrap(), b"hello");
        assert_eq!(decode_base64(&format!(" {}\n", b64(b"hi"))).unwrap(), b"hi");
    }

    #[test]
    fn decode_rejects_garbage() {
        let err = decode_base64("not base64!!").unwrap_err();
        assert!(err.starts_with("Failed to decode the image"));
    }

    #[test]
    fn thumbnail_fits_and_keeps_aspect_ratio() {
        let png = encode_png(&sample(1000, 500)).unwrap();
        let t = image::load_from_memory(&thumbnail_png(&png, 220).unwrap()).unwrap();
        assert_eq!(t.dimensions(), (220, 110));
    }

    #[test]
    fn thumbnail_rejects_non_images() {
        assert!(thumbnail_png(b"nope", 220).is_err());
    }

    #[test]
    fn write_drag_files_creates_both_files() {
        let dir = temp_dir("drag");
        let png = encode_png(&sample(600, 300)).unwrap();
        let files = write_drag_files(&dir, 42, &png).unwrap();
        assert!(files.path.ends_with("cheky-42.png"));
        assert!(files.icon.ends_with("cheky-42-icon.png"));
        assert_eq!(std::fs::read(&files.path).unwrap(), png);
        let icon = image::open(&files.icon).unwrap();
        assert_eq!(icon.dimensions(), (DRAG_ICON_SIZE, DRAG_ICON_SIZE / 2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn write_drag_files_leaves_nothing_on_bad_input() {
        let dir = temp_dir("drag-bad");
        assert!(write_drag_files(&dir, 1, b"nope").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
