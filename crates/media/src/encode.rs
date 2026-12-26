use crate::system::init_thread;
use anyhow::{ensure, Context, Result};
use image::RgbaImage;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Media::MediaFoundation::*;

/// Writes H.264 MP4 files. Used to render the example catalog previews and test clips.
pub struct Encoder {
    writer: IMFSinkWriter,
    size: (u32, u32),
    fps: u32,
    frames: i64,
}

impl Encoder {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Self> {
        init_thread()?;
        ensure!(width % 2 == 0 && height % 2 == 0 && fps > 0, "H.264 needs even dimensions");
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: COM calls on live objects; `name` is NUL-terminated.
        unsafe {
            let writer = MFCreateSinkWriterFromURL(PCWSTR(name.as_ptr()), None, None)
                .with_context(|| format!("cannot create {}", path.display()))?;
            let format = |subtype| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, (width as u64) << 32 | height as u64)?;
                t.SetUINT64(&MF_MT_FRAME_RATE, (fps as u64) << 32 | 1)?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                Ok(t)
            };
            let output = format(&MFVideoFormat_H264)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            let input = format(&MFVideoFormat_RGB32)?;
            // Positive stride: rows are stored top to bottom.
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            let stream = writer.AddStream(&output)?;
            writer.SetInputMediaType(stream, &input, None).context("no H.264 encoder is available")?;
            writer.BeginWriting()?;
            Ok(Self { writer, size: (width, height), fps, frames: 0 })
        }
    }

    pub fn push(&mut self, frame: &RgbaImage) -> Result<()> {
        ensure!(frame.dimensions() == self.size, "frame size changed");
        let length = frame.as_raw().len();
        // SAFETY: the buffer is `length` bytes long and only written while locked.
        unsafe {
            let buffer = MFCreateMemoryBuffer(length as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            let target = std::slice::from_raw_parts_mut(data, length);
            for (to, from) in target.chunks_exact_mut(4).zip(frame.as_raw().chunks_exact(4)) {
                to.copy_from_slice(&[from[2], from[1], from[0], 255]);
            }
            buffer.Unlock()?;
            buffer.SetCurrentLength(length as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            let at = |n: i64| n * 10_000_000 / self.fps as i64;
            sample.SetSampleTime(at(self.frames))?;
            sample.SetSampleDuration(at(self.frames + 1) - at(self.frames))?;
            self.writer.WriteSample(0, &sample)?;
        }
        self.frames += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        // SAFETY: called once, after which the writer is dropped.
        unsafe { self.writer.Finalize() }.context("the video could not be finished")
    }
}
