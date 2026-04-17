pub mod spectrogram;
pub mod waveform;

use crate::analysis::cache::FftCache;
use crate::analysis::fft::AudioBuffer;
use crate::render::{RenderConfig, Viewport, VisualizationMode};

pub struct SoftwareRenderer;

impl SoftwareRenderer {
    pub fn render(
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Vec<u8> {
        let w = config.width as usize;
        let h = config.height as usize;
        let mut pixels = vec![0u8; w * h * 4];
        // Fill background
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&config.background);
        }

        match &config.mode {
            VisualizationMode::Waveform(style) => {
                waveform::render(&mut pixels, audio, config, viewport, *style);
            }
            VisualizationMode::MelSpectrogram => {
                spectrogram::render(&mut pixels, cache, config, viewport, 0, h);
            }
            VisualizationMode::Combined { waveform_fraction } => {
                let wave_h = (h as f32 * waveform_fraction).round() as usize;
                let spec_h = h - wave_h;
                let wave_pixels = &mut pixels[..wave_h * w * 4];
                waveform::render(
                    wave_pixels,
                    audio,
                    config,
                    viewport,
                    crate::render::WaveformStyle::Monochrome,
                );
                spectrogram::render(&mut pixels, cache, config, viewport, wave_h, spec_h);
            }
        }

        pixels
    }
}
