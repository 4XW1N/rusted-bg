//! Video playback, thumbnails and picture loading.
//!
//! On Windows, playback uses Media Foundation, which ships with the system: hardware decoding
//! through DXVA, no codec DLLs to redistribute and no codec licences to pass on.
//! On Linux a small bundled ffmpeg runs as a child process, so a damaged video or a faulty
//! graphics driver cannot take the wallpaper down with it.

#[cfg(windows)]
mod encode;
#[cfg(unix)]
mod linux;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod system;

#[cfg(windows)]
pub use {
    encode::Encoder,
    player::{D3d, Player},
    probe::video_thumbnail,
    system::init_thread,
};
#[cfg(unix)]
pub use linux::{init_thread, video_thumbnail, D3d, Encoder, Frame, Player};

use anyhow::{Context, Result};
use image::{ImageDecoder, ImageReader, RgbaImage};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerState {
    Loading,
    Ready,
    Failed(String),
}

/// The most a player has to deliver; zero means no limit. Linux decodes no more than that.
/// Windows scales on the graphics card and ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// Average brightness, used to skip black frames for thumbnails.
fn brightness(picture: &RgbaImage) -> u32 {
    let (sum, count) = picture
        .as_raw()
        .chunks_exact(4)
        .step_by(37)
        .fold((0u64, 0u64), |(s, n), p| (s + p[0] as u64 + p[1] as u64 + p[2] as u64, n + 3));
    (sum / count.max(1)) as u32
}

/// Loads a picture upright and no larger than `max_side`. Returns it with its original size.
pub fn load_image(path: &Path, max_side: u32) -> Result<(RgbaImage, (u32, u32))> {
    let reader = ImageReader::open(path)
        .with_context(|| format!("cannot open {}", path.display()))?
        .with_guessed_format()?;
    let mut decoder = reader.into_decoder().context("this picture format is not supported")?;
    let orientation = decoder.orientation()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).context("this picture is damaged")?;
    picture.apply_orientation(orientation);
    let size = (picture.width(), picture.height());
    if size.0.max(size.1) > max_side {
        // `thumbnail` averages while shrinking a lot; `resize` is sharper for small reductions.
        picture = if size.0.max(size.1) > max_side * 3 {
            picture.thumbnail(max_side, max_side)
        } else {
            picture.resize(max_side, max_side, image::imageops::FilterType::CatmullRom)
        };
    }
    Ok((picture.into_rgba8(), size))
}

#[cfg(test)]
mod tests;
