use crate::{explain, init_thread, open_stream};
use anyhow::{anyhow, bail, Context, Result};
use image::RgbaImage;
use std::path::Path;
use windows::core::{Interface, GUID};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Reads a video's properties and one representative frame that fits in `max` pixels.
/// Only the frames around one seek point are decoded.
pub fn video_thumbnail(path: &Path, max: (u32, u32)) -> Result<(VideoInfo, RgbaImage)> {
    init_thread()?;
    let stream = open_stream(path)?;
    read(&stream, max).map_err(|error| match error.downcast_ref::<windows::core::Error>() {
        Some(e) => anyhow!(explain(e.code())),
        None => error,
    })
}

fn read(stream: &IMFByteStream, max: (u32, u32)) -> Result<(VideoInfo, RgbaImage)> {
    // SAFETY: COM calls on live objects with valid out-parameters throughout.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.context("no attributes")?;
        // Lets the reader convert to RGB and scale down by itself.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromByteStream(stream, &attributes)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(VIDEO, true).map_err(|_| anyhow!("this file has no video track"))?;

        let native = reader.GetNativeMediaType(VIDEO, 0)?;
        let (width, height) = unpack(native.GetUINT64(&MF_MT_FRAME_SIZE)?);
        if width == 0 || height == 0 {
            bail!("the video does not report its size");
        }
        let duration = reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|v| u64::try_from(&v).ok())
            .unwrap_or(0);
        let info = VideoInfo { width, height, duration_seconds: duration as f64 / 1e7 };

        let ratio = (max.0 as f64 / width as f64).min(max.1 as f64 / height as f64).min(1.0);
        // Even sizes keep every chroma converter happy.
        let even = |v: u32| ((v as f64 * ratio / 2.0).round() as u32 * 2).max(2);
        let (tw, th) = (even(width), even(height));
        let format = MFCreateMediaType()?;
        format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        format.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        format.SetUINT64(&MF_MT_FRAME_SIZE, (tw as u64) << 32 | th as u64)?;
        reader.SetCurrentMediaType(VIDEO, None, &format)?;

        // Skip fades from black at the start.
        let target = (duration / 10).min(30_000_000) as i64;
        if target > 0 {
            let _ = reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(target));
        }
        let mut best: Option<(u32, RgbaImage)> = None;
        for _ in 0..48 {
            let (mut flags, mut sample) = (0u32, None);
            reader.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(sample) = sample {
                let picture = copy_frame(&sample, tw, th)?;
                let light = brightness(&picture);
                if best.as_ref().is_none_or(|(b, _)| light > *b) {
                    best = Some((light, picture));
                }
                if light > 14 {
                    break;
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        let (_, picture) = best.context("no frame could be decoded")?;
        Ok((info, picture))
    }
}

fn unpack(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

fn brightness(picture: &RgbaImage) -> u32 {
    let (sum, count) = picture
        .as_raw()
        .chunks_exact(4)
        .step_by(37)
        .fold((0u64, 0u64), |(s, n), p| (s + p[0] as u64 + p[1] as u64 + p[2] as u64, n + 3));
    (sum / count.max(1)) as u32
}

unsafe fn copy_frame(sample: &IMFSample, width: u32, height: u32) -> Result<RgbaImage> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    let row_bytes = width as usize * 4;
    let mut push = |row: &[u8]| out.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    // SAFETY: Lock2D returns the first visible row and a signed pitch, valid until Unlock2D;
    // each row slice is exactly the visible width.
    unsafe {
        let buffer = sample.GetBufferByIndex(0)?;
        if let Ok(flat) = buffer.cast::<IMF2DBuffer>() {
            let (mut first, mut pitch) = (std::ptr::null_mut(), 0);
            flat.Lock2D(&mut first, &mut pitch)?;
            for y in 0..height as isize {
                push(std::slice::from_raw_parts(first.offset(y * pitch as isize), row_bytes));
            }
            flat.Unlock2D()?;
        } else {
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let bytes = std::slice::from_raw_parts(data, length as usize);
            for row in bytes.chunks_exact(row_bytes).take(height as usize) {
                push(row);
            }
            buffer.Unlock()?;
        }
    }
    RgbaImage::from_raw(width, height, out).context("the decoder returned an unexpected frame size")
}
