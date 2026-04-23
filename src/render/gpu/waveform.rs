use std::sync::Arc;
use wgpu::util::DeviceExt;
use crate::analysis::fft::AudioBuffer;
use crate::render::{RenderConfig, Viewport};
use crate::error::RenderError;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct WaveformUniforms {
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    foreground: [f32; 4],
}

/// Resources for a single waveform draw call; must outlive the render pass.
pub(super) struct PreparedWaveform {
    bind_group: wgpu::BindGroup,
    _texture: wgpu::Texture,
    _uniform_buf: wgpu::Buffer,
}

pub(super) struct WaveformPipeline {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl WaveformPipeline {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("waveform"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../shaders/waveform.wgsl").into(),
            ),
        });

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("waveform_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float {
                                filterable: true,
                            },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(
                            wgpu::SamplerBindingType::Filtering,
                        ),
                        count: None,
                    },
                ],
            });

        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("waveform_pl"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("waveform"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("waveform_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        Self { device, queue, pipeline, bind_group_layout, sampler }
    }

    /// Upload peak data and create a bind group. Must be called before the render pass opens.
    pub fn prepare(
        &self,
        audio: &AudioBuffer,
        _config: &RenderConfig,
        viewport: &Viewport,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
    ) -> Result<PreparedWaveform, RenderError> {
        let width = (x_max - x_min).max(1.0) as usize;

        let sr = audio.sample_rate as f32;
        let start = ((viewport.time_range.start * sr) as usize).min(audio.samples.len());
        let end = ((viewport.time_range.end * sr) as usize).min(audio.samples.len());

        // Build Rg8Unorm data: R=peak_max, G=peak_min, mapped from [-1,1] → [0,1]
        let mut raw = vec![128u8; width * 2]; // default: silence at midpoint
        if end > start {
            let samples = &audio.samples[start..end];
            let samples_per_col = (samples.len() as f32 / width as f32).max(1.0);
            for col in 0..width {
                let s0 = (col as f32 * samples_per_col) as usize;
                let s1 = ((col + 1) as f32 * samples_per_col) as usize;
                let s1 = s1.min(samples.len());
                let (peak_min, peak_max) = samples[s0..s1]
                    .iter()
                    .fold((0.0f32, 0.0f32), |(mn, mx), &s| (mn.min(s), mx.max(s)));
                raw[col * 2] =
                    ((peak_max.clamp(-1.0, 1.0) + 1.0) * 0.5 * 255.0) as u8;
                raw[col * 2 + 1] =
                    ((peak_min.clamp(-1.0, 1.0) + 1.0) * 0.5 * 255.0) as u8;
            }
        }

        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("waveform_data"),
                size: wgpu::Extent3d {
                    width: width as u32,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &raw,
        );
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let uniforms = WaveformUniforms {
            x_min,
            x_max,
            y_min,
            y_max,
            foreground: [1.0, 1.0, 1.0, 1.0],
        };
        let uniform_buf =
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("waveform_uniforms"),
                contents: bytemuck::bytes_of(&uniforms),
                usage: wgpu::BufferUsages::UNIFORM,
            });

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("waveform_bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        Ok(PreparedWaveform {
            bind_group,
            _texture: texture,
            _uniform_buf: uniform_buf,
        })
    }

    /// Record draw calls. `prepared` must outlive `pass`.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        prepared: &'a PreparedWaveform,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &prepared.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}
