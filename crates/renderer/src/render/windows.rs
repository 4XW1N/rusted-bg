//! Windows: flip-model swap chains for video, DXGI surfaces for the rest.

use super::*;
use crate::window::{FINISHED, RELEASE};
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ShowWindowAsync, SW_SHOWNA};

/// Window handles as numbers, because the handle types cannot change threads.
pub type WindowRef = isize;
pub type Control = isize;

/// Media Foundation delivers every frame; the render loop skips the surplus.
pub const DECODES_AT_LIMIT: bool = false;
/// Video has its own Direct3D 11 device.
pub const VIDEO_NEEDS_GPU: bool = false;

fn post(control: isize, message: u32, value: isize) {
    // SAFETY: posting to a handle that may be gone simply fails.
    let _ = unsafe { PostMessageW(Some(HWND(control as *mut _)), message, WPARAM(0), LPARAM(value)) };
}

pub fn release(control: &Control, window: WindowRef) {
    post(*control, RELEASE, window);
}

pub fn finished(control: &Control) {
    post(*control, FINISHED, 0);
}

pub fn show(window: &WindowRef) {
    // SAFETY: asynchronous, so this thread never waits for the window thread.
    let _ = unsafe { ShowWindowAsync(HWND(*window as *mut _), SW_SHOWNA) };
}

pub fn before_present(_: &WindowRef) {}

pub fn hidden(_: &WindowRef) -> bool {
    false
}

pub fn scales_frames(_: &WindowRef) -> bool {
    true
}

pub fn instance(_: &WindowRef) -> wgpu::Instance {
    procedural::create_instance()
}

pub fn surface_target(window: &WindowRef) -> Result<wgpu::SurfaceTargetUnsafe> {
    use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
    let handle = Win32WindowHandle::new((*window).try_into().context("the wallpaper window is gone")?);
    Ok(wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::Win32(handle),
    })
}

pub struct VideoOut(IDXGISwapChain1);

impl Renderer {
    pub(super) fn make_video_out(&mut self, window: WindowRef, source: &Source, pixels: (u32, u32)) -> Result<VideoOut> {
        make_swap_chain(&source.d3d, window, pixels).map(VideoOut)
    }
}

impl VideoOut {
    pub fn resize(&mut self, _: Option<&Gpu>, pixels: (u32, u32)) -> Result<()> {
        // SAFETY: no back buffer references are held between frames.
        unsafe { self.0.ResizeBuffers(0, pixels.0, pixels.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) }?;
        Ok(())
    }

    pub fn present(&mut self, _: Option<&Gpu>, source: &Source, scale: ScaleMode, output: (u32, u32), pixels: (u32, u32)) -> Result<bool> {
        // SAFETY: the back buffer reference is dropped before presenting.
        unsafe {
            let buffer: ID3D11Texture2D = self.0.GetBuffer(0)?;
            source.player.borrow().draw(&source.d3d, &buffer, scale, output, pixels)?;
            drop(buffer);
            self.0.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        Ok(true)
    }
}

fn make_swap_chain(d3d: &D3d, hwnd: isize, pixels: (u32, u32)) -> Result<IDXGISwapChain1> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: pixels.0,
        Height: pixels.1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    // SAFETY: the window outlives the swap chain: it is destroyed only after its release.
    unsafe {
        let device: IDXGIDevice = d3d.device.cast()?;
        let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
        let swap = factory.CreateSwapChainForHwnd(&d3d.device, HWND(hwnd as *mut _), &desc, None, None)?;
        let _ = factory.MakeWindowAssociation(HWND(hwnd as *mut _), DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
        Ok(swap)
    }
}

/// The compositor's refresh period and the time since its last refresh, in seconds.
pub fn refresh() -> Option<(f64, f64)> {
    let mut info = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let mut counter = 0;
    // SAFETY: cbSize is set and both out-parameters are valid. A null window asks for the desktop.
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).ok()?;
        QueryPerformanceCounter(&mut counter).ok()?;
    }
    let rate = info.rateRefresh.uiNumerator as f64 / (info.rateRefresh.uiDenominator as f64).max(1.0);
    let (period, last) = (info.qpcRefreshPeriod as f64, info.qpcVBlank as f64);
    if !(20.0..1000.0).contains(&rate) || period <= 0.0 {
        return None;
    }
    let period_seconds = 1.0 / rate;
    Some((period_seconds, (counter as f64 - last) / period * period_seconds))
}
