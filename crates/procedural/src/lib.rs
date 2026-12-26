//! GPU rendering of the built-in procedural wallpapers and of still images.
//!
//! The same [`Engine`] draws the desktop wallpaper, the editor preview and the
//! thumbnails, so what the user sees in the app is what they get on the desktop.

use anyhow::{anyhow, Context, Result};
use bytemuck::{Pod, Zeroable};
use shared::{Placement, ProcParams, ShaderId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const COMMON: &str = include_str!("../../../assets/shaders/common.wgsl");
const IMAGE: &str = include_str!("../../../assets/shaders/image.wgsl");
const VIDEO: &str = include_str!("../../../assets/shaders/video.wgsl");

/// Largest still image kept on the GPU; bigger pictures are scaled down first.
pub const MAX_IMAGE_SIDE: u32 = 4096;

pub fn shader_source(id: ShaderId) -> String {
    let body = match id {
        ShaderId::NeonHorizon => include_str!("../../../assets/shaders/neon-horizon.wgsl"),
        ShaderId::AuroraDrift => include_str!("../../../assets/shaders/aurora-drift.wgsl"),
        ShaderId::EmberWaves => include_str!("../../../assets/shaders/ember-waves.wgsl"),
        ShaderId::OceanPulse => include_str!("../../../assets/shaders/ocean-pulse.wgsl"),
        ShaderId::VioletGrid => include_str!("../../../assets/shaders/violet-grid.wgsl"),
        ShaderId::SolarDust => include_str!("../../../assets/shaders/solar-dust.wgsl"),
    };
    format!("{COMMON}\n{body}")
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    resolution: [f32; 2],
    time: f32,
    brightness: f32,
    offset: [f32; 2],
    scale: f32,
    density: f32,
    colors: [[f32; 4]; 4],
}

impl Uniforms {
    fn new(params: &ProcParams, time: f32, width: u32, height: u32) -> Self {
        Self {
            resolution: [width.max(1) as f32, height.max(1) as f32],
            time,
            brightness: params.brightness,
            offset: params.offset,
            scale: params.scale,
            density: params.density,
            colors: params.palette.map(|c| {
                let [r, g, b] = c.map(|v| v as f32 / 255.0);
                [r, g, b, 1.0]
            }),
        }
    }
}

/// DirectX 12 only: it is present on every supported Windows version and avoids loading a
/// second graphics driver.
#[cfg(windows)]
const BACKENDS: wgpu::Backends = wgpu::Backends::DX12;
// Vulkan where there is a driver, OpenGL for older graphics.
#[cfg(target_os = "macos")]
const BACKENDS: wgpu::Backends = wgpu::Backends::METAL;
#[cfg(not(any(windows, target_os = "macos")))]
const BACKENDS: wgpu::Backends = wgpu::Backends::VULKAN.union(wgpu::Backends::GL);

#[cfg(windows)]
const NO_ADAPTER: &str = "no DirectX 12 graphics adapter is available";
#[cfg(target_os = "macos")]
const NO_ADAPTER: &str = "no Metal graphics adapter is available";
#[cfg(not(any(windows, target_os = "macos")))]
const NO_ADAPTER: &str = "no Vulkan or OpenGL graphics driver is available";

/// An instance for drawing to memory, and on Windows also to windows.
pub fn create_instance() -> wgpu::Instance {
    instance(wgpu::InstanceDescriptor::new_without_display_handle())
}

/// An instance that can draw to the windows of `display`. OpenGL needs to know it up front.
pub fn create_instance_on(display: Box<dyn wgpu::wgt::WgpuHasDisplayHandle>) -> wgpu::Instance {
    instance(wgpu::InstanceDescriptor::new_with_display_handle(display))
}

fn instance(mut desc: wgpu::InstanceDescriptor) -> wgpu::Instance {
    desc.backends = BACKENDS;
    desc.flags = wgpu::InstanceFlags::empty();
    wgpu::Instance::new(desc)
}

/// Creates a device on the most power-efficient adapter.
pub fn create_device(instance: &wgpu::Instance) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    create_device_for(instance, None)
}

/// Like [`create_device`], but only on an adapter that can show pictures on `surface`.
pub fn create_device_for(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let request = |fallback| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: fallback,
            compatible_surface: surface,
            ..Default::default()
        }))
    };
    let adapter = request(false).or_else(|_| request(true)).context(NO_ADAPTER)?;
    // OpenGL ES 3.0 has no compute shaders, and nothing here needs them.
    let limits =
        if cfg!(windows) { wgpu::Limits::downlevel_defaults() } else { wgpu::Limits::downlevel_webgl2_defaults() };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("rusted-bg"),
        required_limits: limits.using_resolution(adapter.limits()),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
    .context("the graphics device could not be created")?;
    Ok((adapter, device, queue))
}

/// Per-output state of one procedural wallpaper.
pub struct ProcInstance {
    pub shader: ShaderId,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    pipeline: Arc<wgpu::RenderPipeline>,
}

/// A still image on the GPU, with its placement on one output.
pub struct ImageInstance {
    size: (u32, u32),
    placement: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// A video on the GPU: three planes that every new frame overwrites.
pub struct VideoInstance {
    size: (u32, u32),
    planes: [wgpu::Texture; 3],
    placement: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl VideoInstance {
    /// Size of the frames it takes.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipelines: Mutex<HashMap<ShaderId, Arc<wgpu::RenderPipeline>>>,
    image: Mutex<Option<Arc<PicturePipeline>>>,
    video: Mutex<Option<Arc<PicturePipeline>>>,
}

/// Draws one or more textures as a rectangle; stills and videos differ in the shader.
struct PicturePipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Engine {
    /// `format` must be a non-sRGB format: the shaders output display-referred colours.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("procedural"),
            entries: &[uniform_entry(wgpu::ShaderStages::FRAGMENT)],
        });
        Self { device, queue, format, layout, pipelines: Default::default(), image: Default::default(), video: Default::default() }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    fn pipeline(&self, id: ShaderId) -> Arc<wgpu::RenderPipeline> {
        let mut pipelines = self.pipelines.lock().unwrap();
        pipelines
            .entry(id)
            .or_insert_with(|| {
                let pipeline = self.build_pipeline(id.spec().slug, &shader_source(id), &self.layout, wgpu::PrimitiveTopology::TriangleList);
                Arc::new(pipeline)
            })
            .clone()
    }

    fn build_pipeline(
        &self,
        label: &str,
        source: &str,
        layout: &wgpu::BindGroupLayout,
        topology: wgpu::PrimitiveTopology,
    ) -> wgpu::RenderPipeline {
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState { topology, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(self.format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    pub fn procedural(&self, shader: ShaderId) -> ProcInstance {
        let uniforms = self.uniform_buffer(size_of::<Uniforms>());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("procedural"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        ProcInstance { shader, uniforms, bind_group, pipeline: self.pipeline(shader) }
    }

    fn uniform_buffer(&self, size: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: size as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// `time` is animation time: the caller integrates it, so speed changes never jump.
    pub fn update(&self, instance: &ProcInstance, params: &ProcParams, time: f32, width: u32, height: u32) {
        self.update_staged(instance, params, time, width, height, 1.0);
    }

    /// `stage` is how far the sun of Neon Horizon has risen, from 0 to 1. Other scenes ignore it.
    pub fn update_staged(&self, instance: &ProcInstance, params: &ProcParams, time: f32, width: u32, height: u32, stage: f32) {
        let mut uniforms = Uniforms::new(params, time, width, height);
        uniforms.colors[3][3] = stage;
        self.queue.write_buffer(&instance.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    pub fn draw(instance: &ProcInstance, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&instance.pipeline);
        pass.set_bind_group(0, &instance.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn image(&self, picture: &image::RgbaImage) -> ImageInstance {
        let pipe = self.image_pipeline();
        let size = picture.dimensions();
        let texture = self.texture("picture", size, wgpu::TextureFormat::Rgba8Unorm);
        self.upload(&texture, picture.as_raw(), size, 4);
        let placement = self.uniform_buffer(32);
        let bind_group = self.bind_picture(&pipe, &placement, &[&texture]);
        ImageInstance { size, placement, bind_group }
    }

    pub fn place_image(&self, image: &ImageInstance, mode: shared::ScaleMode, width: u32, height: u32) {
        self.place(&image.placement, image.size, mode, (width, height));
    }

    pub fn draw_image(&self, image: &ImageInstance, pass: &mut wgpu::RenderPass<'_>) {
        Self::draw_picture(&self.image_pipeline(), &image.bind_group, pass);
    }

    /// Room for the frames of a video. `size` is even: the colour planes have half of it.
    pub fn video(&self, size: (u32, u32)) -> VideoInstance {
        let pipe = self.video_pipeline();
        let half = (size.0 / 2, size.1 / 2);
        let planes = [size, half, half].map(|size| self.texture("video", size, wgpu::TextureFormat::R8Unorm));
        let placement = self.uniform_buffer(32);
        let bind_group = self.bind_picture(&pipe, &placement, &[&planes[0], &planes[1], &planes[2]]);
        VideoInstance { size, planes, placement, bind_group }
    }

    /// Takes the brightness, blue and red planes of a frame, tightly packed.
    pub fn upload_video(&self, video: &VideoInstance, planes: [&[u8]; 3]) {
        let half = (video.size.0 / 2, video.size.1 / 2);
        for ((texture, data), size) in video.planes.iter().zip(planes).zip([video.size, half, half]) {
            self.upload(texture, data, size, 1);
        }
    }

    /// `shown` is the size the video is meant to have, which can be larger than its frames.
    pub fn place_video(&self, video: &VideoInstance, shown: (u32, u32), mode: shared::ScaleMode, width: u32, height: u32) {
        self.place(&video.placement, shown, mode, (width, height));
    }

    pub fn draw_video(&self, video: &VideoInstance, pass: &mut wgpu::RenderPass<'_>) {
        Self::draw_picture(&self.video_pipeline(), &video.bind_group, pass);
    }

    fn texture(&self, label: &str, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent(size.0, size.1),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    fn upload(&self, texture: &wgpu::Texture, data: &[u8], size: (u32, u32), pixel_bytes: u32) {
        self.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * pixel_bytes), rows_per_image: None },
            extent(size.0, size.1),
        );
    }

    fn place(&self, buffer: &wgpu::Buffer, picture: (u32, u32), mode: shared::ScaleMode, output: (u32, u32)) {
        let Placement { src, dst } =
            mode.layout((picture.0 as f32, picture.1 as f32), (output.0 as f32, output.1 as f32));
        self.queue.write_buffer(buffer, 0, bytemuck::cast_slice(&[src, dst]));
    }

    fn draw_picture(pipe: &PicturePipeline, bind_group: &wgpu::BindGroup, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&pipe.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..4, 0..1);
    }

    fn bind_picture(&self, pipe: &PicturePipeline, placement: &wgpu::Buffer, textures: &[&wgpu::Texture]) -> wgpu::BindGroup {
        let views: Vec<_> = textures.iter().map(|t| t.create_view(&Default::default())).collect();
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: placement.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&pipe.sampler) },
        ];
        entries.extend(views.iter().zip(TEXTURE_BINDINGS).map(|(view, binding)| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        }));
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout: &pipe.layout,
            entries: &entries,
        })
    }

    fn image_pipeline(&self) -> Arc<PicturePipeline> {
        let mut slot = self.image.lock().unwrap();
        slot.get_or_insert_with(|| Arc::new(self.picture_pipeline("picture", IMAGE, 1))).clone()
    }

    fn video_pipeline(&self) -> Arc<PicturePipeline> {
        let mut slot = self.video.lock().unwrap();
        slot.get_or_insert_with(|| Arc::new(self.picture_pipeline("video", VIDEO, 3))).clone()
    }

    fn picture_pipeline(&self, label: &str, source: &str, textures: usize) -> PicturePipeline {
        let mut entries = vec![
            uniform_entry(wgpu::ShaderStages::VERTEX),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ];
        entries.extend(TEXTURE_BINDINGS[..textures].iter().map(|&binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }));
        let layout = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries });
        let pipeline = self.build_pipeline(label, source, &layout, wgpu::PrimitiveTopology::TriangleStrip);
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        PicturePipeline { pipeline, layout, sampler }
    }

    /// Runs one pass that clears `view` to black and then draws.
    pub fn render(&self, view: &wgpu::TextureView, draw: impl FnOnce(&mut wgpu::RenderPass<'_>)) -> wgpu::CommandBuffer {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            draw(&mut pass);
        }
        encoder.finish()
    }

    /// Renders one frame to memory. Blocks until the GPU is done, so keep it off the UI thread.
    pub fn snapshot(&self, shader: ShaderId, params: &ProcParams, time: f32, width: u32, height: u32) -> Result<image::RgbaImage> {
        let instance = self.procedural(shader);
        self.update(&instance, params, time, width, height);
        self.read_back(width, height, |pass| Self::draw(&instance, pass))
    }

    /// Runs one pass on a texture and copies the result to memory.
    fn read_back(&self, width: u32, height: u32, draw: impl FnOnce(&mut wgpu::RenderPass<'_>)) -> Result<image::RgbaImage> {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("snapshot"),
            size: extent(width, height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let commands = self.render(&view, draw);

        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("snapshot"),
            size: stride as u64 * height as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut copy = self.device.create_command_encoder(&Default::default());
        copy.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            extent(width, height),
        );
        self.queue.submit([commands, copy.finish()]);

        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).context("the graphics device stopped responding")?;
        rx.recv().context("the graphics device was lost")?.context("cannot read the frame back")?;

        let data = buffer.slice(..).get_mapped_range()?;
        let swap = matches!(self.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in data.chunks_exact(stride as usize) {
            for p in row[..width as usize * 4].chunks_exact(4) {
                pixels.extend_from_slice(&if swap { [p[2], p[1], p[0], 255] } else { [p[0], p[1], p[2], 255] });
            }
        }
        image::RgbaImage::from_raw(width, height, pixels).ok_or_else(|| anyhow!("frame size mismatch"))
    }
}

/// Where the shaders expect their textures; the sampler sits at 2.
const TEXTURE_BINDINGS: [u32; 3] = [1, 3, 4];

fn uniform_entry(visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d { width, height, depth_or_array_layers: 1 }
}

#[cfg(test)]
mod tests;
