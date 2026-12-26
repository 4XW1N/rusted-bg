//! macOS: everything is drawn by wgpu, through Metal.

use super::*;
use crate::window::Event;
use procedural::VideoInstance;

pub use crate::window::Control;
pub type WindowRef = platform::desktop::Window;

/// The decoder drops surplus frames itself, so a new limit needs a new decoder.
pub const DECODES_AT_LIMIT: bool = true;
pub const VIDEO_NEEDS_GPU: bool = true;

pub fn release(control: &Control, window: WindowRef) {
    control.send(Event::Release(window));
}

pub fn finished(control: &Control) {
    control.send(Event::Finished);
}

/// Windows appear with their first frame.
pub fn show(_: &WindowRef) {}

pub fn before_present(_: &WindowRef) {}

pub fn hidden(window: &WindowRef) -> bool {
    window.hidden()
}

pub fn scales_frames(window: &WindowRef) -> bool {
    window.scales_frames()
}

pub fn instance(_: &WindowRef) -> wgpu::Instance {
    procedural::create_instance()
}

pub fn surface_target(window: &WindowRef) -> Result<wgpu::SurfaceTargetUnsafe> {
    Ok(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(window.layer()))
}

pub struct VideoOut {
    surface: Surface,
    picture: Option<VideoInstance>,
}

impl Renderer {
    pub(super) fn make_video_out(&mut self, window: WindowRef, _: &Source, pixels: (u32, u32)) -> Result<VideoOut> {
        Ok(VideoOut { surface: self.make_surface(window, pixels)?, picture: None })
    }
}

impl VideoOut {
    pub fn resize(&mut self, gpu: Option<&Gpu>, pixels: (u32, u32)) -> Result<()> {
        (self.surface.config.width, self.surface.config.height) = pixels;
        self.surface.surface.configure(gpu.context("no graphics device")?.engine.device(), &self.surface.config);
        Ok(())
    }

    pub fn present(&mut self, gpu: Option<&Gpu>, source: &Source, scale: ScaleMode, output: (u32, u32), _: (u32, u32)) -> Result<bool> {
        let engine = &gpu.context("no graphics device")?.engine;
        let player = source.player.borrow();
        let picture = &mut self.picture;
        let uploaded = player.with_frame(|frame| {
            let size = (frame.width, frame.height);
            if picture.as_ref().is_none_or(|p| p.size() != size) {
                *picture = Some(engine.video(size));
            }
            engine.upload_video(picture.as_ref().expect("set above"), frame.planes());
        });
        let (Some(()), Some(picture)) = (uploaded, &self.picture) else { return Ok(false) };
        // Center means original pixels, whatever the decoder delivers.
        engine.place_video(picture, player.size(), scale, output.0, output.1);
        self.surface.present(engine, |pass| engine.draw_video(picture, pass))
    }
}

/// There is no common way to ask; frames are paced by the clock instead.
pub fn refresh() -> Option<(f64, f64)> {
    None
}
