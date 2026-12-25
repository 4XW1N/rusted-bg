//! Video playback, thumbnails and picture loading.
//!
//! Playback uses Media Foundation, which ships with Windows: hardware decoding through
//! DXVA, no codec DLLs to redistribute and no codec licences to pass on.
#![cfg(windows)]

mod encode;
mod player;
mod probe;

pub use encode::Encoder;
pub use player::{D3d, Player, PlayerState};
pub use probe::{video_thumbnail, VideoInfo};

use anyhow::{Context, Result};
use image::{ImageDecoder, ImageReader, RgbaImage};
use std::path::Path;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

/// Prepares the calling thread. Call it on every worker thread that touches media.
pub fn init_thread() -> Result<()> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    // SAFETY: no preconditions. The apartment is kept for the life of the thread on purpose;
    // a thread that already has another apartment type keeps it, which is fine for our use.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    STARTED
        // SAFETY: no preconditions; the platform is never shut down while the process lives.
        .get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| e.message()))
        .clone()
        .map_err(anyhow::Error::msg)
        .context("Windows media playback is unavailable (Windows N editions need the Media Feature Pack)")
}

/// Opens through a byte stream so names with `#`, `%` or non-Latin letters need no URL escaping.
fn open_stream(path: &Path) -> Result<IMFByteStream> {
    let name: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    };
    // SAFETY: `name` is NUL-terminated and outlives the call.
    unsafe { MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, PCWSTR(name.as_ptr())) }
        .with_context(|| format!("cannot open {}", path.display()))
}

/// Explains the failures people actually hit.
pub(crate) fn explain(code: windows::core::HRESULT) -> String {
    match code {
        MF_E_TOPO_CODEC_NOT_FOUND | MF_E_INVALIDMEDIATYPE | MF_E_UNSUPPORTED_BYTESTREAM_TYPE => {
            "Windows has no decoder for this video. Install the matching codec (AV1, VP9 or HEVC Video Extensions) from the Microsoft Store, or convert the video to H.264 MP4".into()
        }
        other => {
            let text = other.message();
            if text.trim().is_empty() { format!("media error {:#010x}", other.0) } else { text.trim().to_owned() }
        }
    }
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
