use std::sync::Arc;
use wgpu::util::DeviceExt;
use crate::analysis::cache::FftCache;
use crate::analysis::normalize::NormalizationStrategy;
use crate::render::{ColorMap, RenderConfig, Viewport};
use crate::error::RenderError;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SpectrogramUniforms {
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    colormap_id: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

fn colormap_id(map: ColorMap) -> u32 {
    match map {
        ColorMap::Viridis => 0,
        ColorMap::Magma => 1,
        ColorMap::Inferno => 2,
        ColorMap::Plasma => 3,
        ColorMap::Grayscale => 4,
    }
}

/// Resources for a single spectrogram draw call; must outlive the render pass.
pub(super) struct PreparedSpectrogram {
    bind_group: wgpu::BindGroup,
    _texture: wgpu::Texture,
    _uniform_buf: wgpu::Buffer,
}

pub(super) struct SpectrogramPipeline {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl SpectrogramPipeline {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spectrogram"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../shaders/spectrogram.wgsl").into(),
            ),
        });

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("spectrogram_bgl"),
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
                label: Some("spectrogram_pl"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("spectrogram"),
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
            label: Some("spectrogram_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self { device, queue, pipeline, bind_group_layout, sampler }
    }

    /// Normalize and upload spectrogram data. Must be called before the render pass opens.
    pub fn prepare(
        &self,
        cache: &FftCache,
        config: &RenderConfig,
        viewport: &Viewport,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
    ) -> Result<Option<PreparedSpectrogram>, RenderError> {
        let mel_frames = match &cache.mel_frames {
            Some(f) => f,
            None => return Ok(None),
        };

        let frames: Vec<_> = mel_frames
            .iter()
            .filter(|f| {
                f.time_secs >= viewport.time_range.start
                    && f.time_secs < viewport.time_range.end
            })
            .collect();

        if frames.is_empty() {
            return Ok(None);
        }

        let num_frames = frames.len();
        let num_bands = frames[0].energies.len();

        // Cap texture width to the render target width so we never exceed the
        // WebGL2 max texture dimension (2048) and avoid uploading more columns
        // than there are output pixels. When downsampling, max-pool frame groups
        // so spectral peaks are preserved.
        let tex_width = num_frames.min(config.width as usize).max(1);

        let global_peak = frames
            .iter()
            .flat_map(|f| f.energies.iter())
            .cloned()
            .fold(0.0f32, f32::max);

        // Texture layout: width=tex_width (time), height=num_bands (freq)
        // Row bi contains frame data for band bi (bi=0 is lowest freq).
        let mut pixels = vec![0u8; tex_width * num_bands];
        for col in 0..tex_width {
            let f0 = (col * num_frames) / tex_width;
            let f1 = (((col + 1) * num_frames) / tex_width).min(num_frames).max(f0 + 1);

            // Max-pool energies across the frame group for this column.
            let mut energies = vec![0.0f32; num_bands];
            for fi in f0..f1 {
                for (bi, &e) in frames[fi].energies.iter().enumerate() {
                    if e > energies[bi] { energies[bi] = e; }
                }
            }

            match &config.normalization {
                NormalizationStrategy::PerFrame => {
                    NormalizationStrategy::apply_per_frame(&mut energies);
                }
                NormalizationStrategy::Global => {
                    NormalizationStrategy::apply_global(&mut energies, global_peak);
                }
                NormalizationStrategy::LogDb { ref_magnitude, floor_db } => {
                    NormalizationStrategy::apply_log_db(
                        &mut energies,
                        *ref_magnitude,
                        *floor_db,
                    );
                }
                NormalizationStrategy::Custom(f) => f(&mut energies),
            }
            for (bi, &v) in energies.iter().enumerate() {
                pixels[bi * tex_width + col] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }

        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("spectrogram_data"),
                size: wgpu::Extent3d {
                    width: tex_width as u32,
                    height: num_bands as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        );
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let uniforms = SpectrogramUniforms {
            x_min,
            x_max,
            y_min,
            y_max,
            colormap_id: colormap_id(config.color_map),
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        };
        let uniform_buf =
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("spectrogram_uniforms"),
                contents: bytemuck::bytes_of(&uniforms),
                usage: wgpu::BufferUsages::UNIFORM,
            });

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spectrogram_bg"),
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

        Ok(Some(PreparedSpectrogram {
            bind_group,
            _texture: texture,
            _uniform_buf: uniform_buf,
        }))
    }

    /// Record draw calls. `prepared` must outlive `pass`.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        prepared: &'a PreparedSpectrogram,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &prepared.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}
