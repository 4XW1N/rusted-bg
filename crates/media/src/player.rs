use crate::{explain, init_thread, open_stream};
use anyhow::{anyhow, Context, Result};
use image::RgbaImage;
use shared::ScaleMode;
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use windows::core::{implement, IUnknown, Interface, BSTR, HRESULT};
use windows::Win32::Foundation::{E_FAIL, HMODULE, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// A Direct3D 11 device that Media Foundation may decode on.
pub struct D3d {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
}

impl D3d {
    pub fn new() -> Result<Arc<Self>> {
        init_thread()?;
        let create = |driver, flags| -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
            let (mut device, mut context) = (None, None);
            // SAFETY: valid out-parameters; no software module is passed.
            unsafe {
                D3D11CreateDevice(None, driver, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            }
            device.zip(context).ok_or_else(|| E_FAIL.into())
        };
        let base = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let (device, context) = create(D3D_DRIVER_TYPE_HARDWARE, base | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE, base))
            .or_else(|_| create(D3D_DRIVER_TYPE_WARP, base))
            .context("no Direct3D 11 device is available")?;
        // SAFETY: plain COM calls on live objects. Multithread protection is required because
        // the media engine decodes on its own threads with this same device.
        unsafe {
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or_else(|| anyhow!("no DXGI device manager"))?;
            manager.ResetDevice(&device, token)?;
            Ok(Arc::new(Self { device, context, manager }))
        }
    }

    /// True once the device is gone, for example after a driver update.
    pub fn lost(&self) -> bool {
        // SAFETY: simple query on a live device.
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    fn texture(&self, width: u32, height: u32, staging: bool) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if staging { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
            BindFlags: if staging { 0 } else { D3D11_BIND_RENDER_TARGET.0 as u32 },
            CPUAccessFlags: if staging { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: `desc` is fully initialised and `texture` is a valid out-parameter.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }?;
        texture.ok_or_else(|| anyhow!("no texture"))
    }
}

// SAFETY: the device is free-threaded, and the immediate context is protected by
// ID3D11Multithread, enabled above.
unsafe impl Send for D3d {}
unsafe impl Sync for D3d {}

#[derive(Default)]
struct Events {
    ready: AtomicBool,
    failed: AtomicBool,
    code: AtomicI32,
}

#[implement(IMFMediaEngineNotify)]
struct Callback(Arc<Events>);

impl IMFMediaEngineNotify_Impl for Callback_Impl {
    fn EventNotify(&self, event: u32, _: usize, param2: u32) -> windows::core::Result<()> {
        match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY => self.0.ready.store(true, Ordering::Release),
            MF_MEDIA_ENGINE_EVENT_ERROR | MF_MEDIA_ENGINE_EVENT_RESOURCELOST => {
                self.0.code.store(param2 as i32, Ordering::Release);
                self.0.failed.store(true, Ordering::Release);
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerState {
    Loading,
    Ready,
    Failed(String),
}

/// A looping, muted video. One player can feed any number of outputs.
pub struct Player {
    engine: IMFMediaEngineEx,
    events: Arc<Events>,
    gpu: Option<Arc<D3d>>,
    scratch: RefCell<Scratch>,
}

#[derive(Default)]
struct Scratch {
    size: (u32, u32),
    bitmap: Option<IWICBitmap>,
    target: Option<(ID3D11Texture2D, ID3D11Texture2D)>,
}

impl Player {
    /// Starts loading `path`. With `gpu` frames are decoded and kept on that device;
    /// without it everything is decoded in software.
    pub fn open(path: &Path, gpu: Option<Arc<D3d>>) -> Result<Self> {
        init_thread()?;
        let stream = open_stream(path)?;
        let events = Arc::new(Events::default());
        let callback: IMFMediaEngineNotify = Callback(events.clone()).into();
        // SAFETY: COM calls on live objects with valid out-parameters.
        unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 3)?;
            let attributes = attributes.ok_or_else(|| anyhow!("no attributes"))?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &callback)?;
            attributes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            if let Some(gpu) = &gpu {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &gpu.manager)?;
            }
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
                    .context("the Windows media engine is unavailable")?;
            let engine: IMFMediaEngineEx =
                factory.CreateInstance(MF_MEDIA_ENGINE_FORCEMUTE.0 as u32, &attributes)?.cast()?;
            let player = Self { engine, events, gpu, scratch: Default::default() };
            player.engine.SetLoop(true)?;
            player.engine.SetMuted(true)?;
            player.engine.SetAutoPlay(true)?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            player.engine.SetSourceFromByteStream(&stream, &BSTR::from(name.as_ref()))?;
            Ok(player)
        }
    }

    pub fn state(&self) -> PlayerState {
        if self.events.failed.load(Ordering::Acquire) {
            PlayerState::Failed(explain(HRESULT(self.events.code.load(Ordering::Acquire))))
        } else if self.events.ready.load(Ordering::Acquire) {
            PlayerState::Ready
        } else {
            PlayerState::Loading
        }
    }

    pub fn set_playing(&self, playing: bool) -> Result<()> {
        // SAFETY: plain calls on a live engine.
        unsafe { if playing { self.engine.Play() } else { self.engine.Pause() } }.map_err(Into::into)
    }

    pub fn size(&self) -> (u32, u32) {
        let (mut w, mut h) = (0, 0);
        // SAFETY: valid out-parameters.
        let _ = unsafe { self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) };
        (w, h)
    }

    /// Frames the decoder skipped to stay on time.
    pub fn dropped(&self) -> u64 {
        // SAFETY: plain query on a live engine.
        unsafe { self.engine.GetStatistics(MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED) }
            .ok()
            .and_then(|v| u32::try_from(&v).ok())
            .unwrap_or(0) as u64
    }

    /// True when a frame that has not been shown yet is due now.
    pub fn poll(&self) -> bool {
        let mut time = 0i64;
        // SAFETY: called through the vtable because the safe wrapper hides the difference
        // between S_OK (new frame) and S_FALSE (nothing new).
        let code = unsafe { (Interface::vtable(&self.engine).base__.OnVideoStreamTick)(self.engine.as_raw(), &mut time) };
        code == S_OK
    }

    fn transfer(&self, target: &IUnknown, mode: ScaleMode, output: (u32, u32), pixels: (u32, u32)) -> Result<()> {
        let (vw, vh) = self.size();
        // `output` is the size on the monitor, `pixels` the possibly smaller render size.
        let place = mode.layout((vw as f32, vh as f32), (output.0 as f32, output.1 as f32));
        let src = MFVideoNormalizedRect { left: place.src[0], top: place.src[1], right: place.src[2], bottom: place.src[3] };
        let at = |v: f32, size: u32| (v * size as f32).round() as i32;
        let dst = RECT {
            left: at(place.dst[0], pixels.0),
            top: at(place.dst[1], pixels.1),
            right: at(place.dst[2], pixels.0),
            bottom: at(place.dst[3], pixels.1),
        };
        let border = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: all pointers refer to locals that outlive the call.
        unsafe { self.engine.TransferVideoFrame(target, Some(&src), &dst, Some(&border)) }.map_err(Into::into)
    }

    /// Draws the current frame into `texture`, which must be BGRA and belong to `d3d`.
    pub fn draw(&self, d3d: &D3d, texture: &ID3D11Texture2D, mode: ScaleMode, output: (u32, u32), pixels: (u32, u32)) -> Result<()> {
        if self.gpu.is_some() {
            return self.transfer(&texture.cast()?, mode, output, pixels);
        }
        self.with_software_frame(mode, output, pixels, |data, stride| {
            // SAFETY: `data` holds `stride * height` bytes and the texture has the same size.
            unsafe { d3d.context.UpdateSubresource(texture, 0, None, data.as_ptr().cast(), stride, 0) };
            Ok(())
        })
    }

    /// Copies the current frame to memory, for the preview inside the manager.
    pub fn read(&self, width: u32, height: u32) -> Result<RgbaImage> {
        let size = (width, height);
        let Some(gpu) = &self.gpu else {
            return self.with_software_frame(ScaleMode::Fit, size, size, |data, stride| to_rgba(data, stride as usize, width, height));
        };
        let mut scratch = self.scratch.borrow_mut();
        if scratch.target.is_none() || scratch.size != size {
            scratch.target = Some((gpu.texture(width, height, false)?, gpu.texture(width, height, true)?));
            scratch.size = size;
        }
        let (target, staging) = scratch.target.as_ref().expect("created above");
        self.transfer(&target.cast()?, ScaleMode::Fit, size, size)?;
        // SAFETY: both textures have the same description; the mapped slice is only used
        // between Map and Unmap and covers exactly the mapped rows.
        unsafe {
            gpu.context.CopyResource(staging, target);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let data = std::slice::from_raw_parts(map.pData.cast::<u8>(), map.RowPitch as usize * height as usize);
            let picture = to_rgba(data, map.RowPitch as usize, width, height);
            gpu.context.Unmap(staging, 0);
            picture
        }
    }

    fn with_software_frame<T>(
        &self,
        mode: ScaleMode,
        output: (u32, u32),
        pixels: (u32, u32),
        use_frame: impl FnOnce(&[u8], u32) -> Result<T>,
    ) -> Result<T> {
        let mut scratch = self.scratch.borrow_mut();
        if scratch.bitmap.is_none() || scratch.size != pixels {
            // SAFETY: standard WIC bitmap creation.
            scratch.bitmap = Some(unsafe {
                let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                factory.CreateBitmap(pixels.0, pixels.1, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad)?
            });
            scratch.size = pixels;
        }
        let bitmap = scratch.bitmap.as_ref().expect("created above");
        self.transfer(&bitmap.cast()?, mode, output, pixels)?;
        let area = WICRect { X: 0, Y: 0, Width: pixels.0 as i32, Height: pixels.1 as i32 };
        // SAFETY: the pointer stays valid while `lock` is alive, and `size` is its length.
        unsafe {
            let lock = bitmap.Lock(&area, WICBitmapLockRead.0 as u32)?;
            let (mut size, mut data) = (0, std::ptr::null_mut());
            lock.GetDataPointer(&mut size, &mut data)?;
            use_frame(std::slice::from_raw_parts(data, size as usize), lock.GetStride()?)
        }
    }
}

fn to_rgba(data: &[u8], stride: usize, width: u32, height: u32) -> Result<RgbaImage> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for row in data.chunks(stride).take(height as usize) {
        out.extend(row[..width as usize * 4].chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    }
    RgbaImage::from_raw(width, height, out).ok_or_else(|| anyhow!("frame size mismatch"))
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: Shutdown is required before the last release, and is called once.
        let _ = unsafe { self.engine.Shutdown() };
    }
}

// SAFETY: the media engine is free-threaded in the multithreaded apartment; the scratch
// surfaces are only touched through `&self` on the thread that currently owns the player.
unsafe impl Send for Player {}
