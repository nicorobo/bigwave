pub mod spectrogram;
pub mod targets;
pub mod waveform;

pub use targets::{NativeSurfaceTarget, OffscreenTarget, RenderTarget};

use std::sync::Arc;
use crate::analysis::cache::FftCache;
use crate::analysis::fft::AudioBuffer;
use crate::render::{RenderConfig, Viewport, VisualizationMode};
use crate::error::RenderError;

use spectrogram::SpectrogramPipeline;
use waveform::WaveformPipeline;

pub struct Renderer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    #[allow(dead_code)]
    surface_format: wgpu::TextureFormat,
    waveform: WaveformPipeline,
    spectrogram: SpectrogramPipeline,
}

impl Renderer {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        surface_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        let waveform = WaveformPipeline::new(
            Arc::clone(&device),
            Arc::clone(&queue),
            surface_format,
        );
        let spectrogram = SpectrogramPipeline::new(
            Arc::clone(&device),
            Arc::clone(&queue),
            surface_format,
        );
        Ok(Self { device, queue, surface_format, waveform, spectrogram })
    }

    /// Render to a `wgpu::SurfaceTexture` and present it.
    pub fn render_to_surface(
        &self,
        surface_texture: wgpu::SurfaceTexture,
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Result<(), RenderError> {
        let view =
            surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let width = surface_texture.texture.width();
        let height = surface_texture.texture.height();
        self.render_inner(&view, width, height, cache, audio, config, viewport)?;
        surface_texture.present();
        Ok(())
    }

    /// Render to an existing `wgpu::Texture`.
    /// The texture must have the same format used to create this `Renderer`.
    pub fn render_to_texture(
        &self,
        texture: &wgpu::Texture,
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Result<(), RenderError> {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.render_inner(
            &view,
            texture.width(),
            texture.height(),
            cache,
            audio,
            config,
            viewport,
        )
    }

    fn render_inner(
        &self,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Result<(), RenderError> {
        let w = width as f32;
        let h = height as f32;

        // Prepare all GPU resources before opening the render pass.
        let (wave_prep, spec_prep) = match &config.mode {
            VisualizationMode::Waveform(_) => {
                let w_prep = self.waveform.prepare(audio, config, viewport, 0.0, w, 0.0, h)?;
                (Some(w_prep), None)
            }
            VisualizationMode::MelSpectrogram => {
                let s_prep =
                    self.spectrogram.prepare(cache, config, viewport, 0.0, w, 0.0, h)?;
                (None, s_prep)
            }
            VisualizationMode::Combined { waveform_fraction } => {
                let wave_h = (h * waveform_fraction).round();
                let w_prep =
                    self.waveform.prepare(audio, config, viewport, 0.0, w, 0.0, wave_h)?;
                let s_prep = self.spectrogram.prepare(
                    cache,
                    config,
                    viewport,
                    0.0,
                    w,
                    wave_h,
                    h,
                )?;
                (Some(w_prep), s_prep)
            }
        };

        let bg = config.background;
        let bg_color = wgpu::Color {
            r: bg[0] as f64 / 255.0,
            g: bg[1] as f64 / 255.0,
            b: bg[2] as f64 / 255.0,
            a: bg[3] as f64 / 255.0,
        };

        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("bigwave_render"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bigwave_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(bg_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if let Some(ref prep) = wave_prep {
                self.waveform.draw(&mut pass, prep);
            }
            if let Some(ref prep) = spec_prep {
                self.spectrogram.draw(&mut pass, prep);
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        Ok(())
    }
}
