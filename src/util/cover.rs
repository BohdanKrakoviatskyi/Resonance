//! Cover addresses at the wanted size, and the local playlist cover (`playlistCover.ts`).

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;

/// Side of a saved playlist cover, at most.
pub const COVER_OUTPUT_SIDE: u32 = 1024;
/// Largest file the picker accepts.
pub const COVER_MAX_PICK_BYTES: u64 = 40 * 1024 * 1024;

static BOX_SIZE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"=w(\d+)-h(\d+)").ok());
static SQUARE_SIZE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"=s(\d+)").ok());

/// Asks Google's image server for `px` pixels of width; the aspect ratio is kept.
/// Other addresses are returned unchanged.
pub fn sized(url: &str, px: u32) -> String {
    let google = url.contains("googleusercontent.com") || url.contains("ggpht.com");
    if !google || px == 0 {
        return url.to_owned();
    }
    if let Some(regex) = BOX_SIZE.as_ref()
        && let Some(found) = regex.captures(url)
    {
        let width: u64 = found[1].parse().unwrap_or(1);
        let height: u64 = found[2].parse().unwrap_or(1);
        let scaled = (height * u64::from(px) + width / 2) / width.max(1);
        return regex
            .replace(url, format!("=w{px}-h{scaled}").as_str())
            .into_owned();
    }
    match SQUARE_SIZE.as_ref() {
        Some(regex) => regex.replace(url, format!("=s{px}").as_str()).into_owned(),
        None => url.to_owned(),
    }
}

/// The square cut out of a picked image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoverCrop {
    pub x: u32,
    pub y: u32,
    pub side: u32,
}

/// The centred square of a `width` by `height` image.
pub fn center_crop_of(width: u32, height: u32) -> CoverCrop {
    let side = width.min(height);
    CoverCrop {
        x: (width - side) / 2,
        y: (height - side) / 2,
        side,
    }
}

/// Side of the saved cover for a crop: between 200 and [`COVER_OUTPUT_SIDE`].
pub fn output_side_of(crop: CoverCrop) -> u32 {
    crop.side.clamp(200, COVER_OUTPUT_SIDE)
}

/// Why a picked file is refused, as the i18n key under `playlist.cover.errors`.
pub fn check_picked_file(path: &Path) -> Result<(), &'static str> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("gif") => return Err("playlist.cover.errors.image_animated"),
        Some("png" | "jpg" | "jpeg" | "webp") => {}
        _ => return Err("playlist.cover.errors.image_type"),
    }
    match std::fs::metadata(path) {
        Ok(data) if data.len() > COVER_MAX_PICK_BYTES => Err("playlist.cover.errors.image_too_big"),
        Ok(_) => Ok(()),
        Err(_) => Err("playlist.cover.errors.failed"),
    }
}

/// Largest picture the cover picker decodes; a small compressed file can hide a huge bitmap.
const MAX_COVER_PIXELS: u64 = 64_000_000;
const MAX_COVER_SIDE: u32 = 8192;

/// Crops `source` to its centred square and writes it as png to `target`. Blocking.
pub fn render_cover(source: &Path, target: &Path) -> Result<PathBuf, &'static str> {
    let (width, height) =
        image::image_dimensions(source).map_err(|_| "playlist.cover.errors.image_type")?;
    if u64::from(width) * u64::from(height) > MAX_COVER_PIXELS
        || width.max(height) > MAX_COVER_SIDE
    {
        return Err("playlist.cover.errors.image_too_big");
    }
    let image = image::ImageReader::open(source)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|_| "playlist.cover.errors.failed")?
        .decode()
        .map_err(|_| "playlist.cover.errors.image_type")?;
    let crop = center_crop_of(image.width(), image.height());
    let side = output_side_of(crop);
    let cropped = image
        .crop_imm(crop.x, crop.y, crop.side, crop.side)
        .resize_exact(side, side, image::imageops::FilterType::Lanczos3);
    // the full picture is not needed while the cover is encoded
    drop(image);
    cropped
        .save_with_format(target, image::ImageFormat::Png)
        .map_err(|_| "playlist.cover.errors.failed")?;
    Ok(target.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_google_sizes_only() {
        assert_eq!(
            sized("https://lh3.googleusercontent.com/a=w60-h60-l90-rj", 280),
            "https://lh3.googleusercontent.com/a=w280-h280-l90-rj"
        );
        assert_eq!(
            sized("https://yt3.ggpht.com/a=s88-c-k", 64),
            "https://yt3.ggpht.com/a=s64-c-k"
        );
        assert_eq!(
            sized("https://lh3.googleusercontent.com/a=w1440-h600", 720),
            "https://lh3.googleusercontent.com/a=w720-h300"
        );
        assert_eq!(
            sized("https://i.ytimg.com/vi/x/hq=s1.jpg", 64),
            "https://i.ytimg.com/vi/x/hq=s1.jpg"
        );
    }

    #[test]
    fn crops_the_centred_square() {
        assert_eq!(
            center_crop_of(2000, 1000),
            CoverCrop {
                x: 500,
                y: 0,
                side: 1000
            }
        );
        assert_eq!(
            center_crop_of(1000, 3000),
            CoverCrop {
                x: 0,
                y: 1000,
                side: 1000
            }
        );
        assert_eq!(output_side_of(center_crop_of(4000, 4000)), 1024);
        assert_eq!(output_side_of(center_crop_of(120, 120)), 200);
    }
}
