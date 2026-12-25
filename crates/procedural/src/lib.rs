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

/// Creates a device on the most power-efficient adapter. DirectX 12 only: it is present on
/// every supported Windows version and avoids loading a second graphics driver.
pub fn create_instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    desc.flags = wgpu::InstanceFlags::empty();
    wgpu::Instance::new(desc)
}

pub fn create_device(instance: &wgpu::Instance) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let request = |fallback| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: fallback,
            ..Default::default()
        }))
    };
    let adapter = request(false).or_else(|_| request(true)).context("no DirectX 12 graphics adapter is available")?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("rusted-bg"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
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

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipelines: Mutex<HashMap<ShaderId, Arc<wgpu::RenderPipeline>>>,
    image: Mutex<Option<Arc<ImagePipeline>>>,
}

struct ImagePipeline {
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
        Self { device, queue, format, layout, pipelines: Default::default(), image: Default::default() }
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
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: extent(size.0, size.1),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            picture.as_raw(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: None },
            extent(size.0, size.1),
        );
        let placement = self.uniform_buffer(32);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout: &pipe.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: placement.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&pipe.sampler) },
            ],
        });
        ImageInstance { size, placement, bind_group }
    }

    pub fn place_image(&self, image: &ImageInstance, mode: shared::ScaleMode, width: u32, height: u32) {
        let Placement { src, dst } =
            mode.layout((image.size.0 as f32, image.size.1 as f32), (width as f32, height as f32));
        self.queue.write_buffer(&image.placement, 0, bytemuck::cast_slice(&[src, dst]));
    }

    pub fn draw_image(&self, image: &ImageInstance, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.image_pipeline().pipeline);
        pass.set_bind_group(0, &image.bind_group, &[]);
        pass.draw(0..4, 0..1);
    }

    fn image_pipeline(&self) -> Arc<ImagePipeline> {
        let mut slot = self.image.lock().unwrap();
        slot.get_or_insert_with(|| {
            let layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("picture"),
                entries: &[
                    uniform_entry(wgpu::ShaderStages::VERTEX),
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let pipeline = self.build_pipeline("picture", IMAGE, &layout, wgpu::PrimitiveTopology::TriangleStrip);
            let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            Arc::new(ImagePipeline { pipeline, layout, sampler })
        })
        .clone()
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
        let instance = self.procedural(shader);
        self.update(&instance, params, time, width, height);
        let view = texture.create_view(&Default::default());
        let commands = self.render(&view, |pass| Self::draw(&instance, pass));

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
