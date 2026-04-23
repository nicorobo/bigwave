pub mod analysis;
pub mod decode;
pub mod error;
pub mod render;
pub mod platform;

pub use analysis::{AnalysisParams, FftCache, FftFrame, MelFrame, NormalizationStrategy, WindowFunction};
pub use analysis::fft::{AudioBuffer, compute_cache, cache_is_valid};
pub use decode::AudioSource;
pub use error::Error;
pub use render::{ColorMap, RenderConfig, Viewport, VisualizationMode, WaveformStyle};

#[cfg(feature = "export")]
pub use render_export::{export_png, export_jpeg, thumbnail_bytes};

#[cfg(feature = "export")]
mod render_export {
    use std::io::Write;
    use crate::analysis::cache::FftCache;
    use crate::render::{RenderConfig, Viewport, software::SoftwareRenderer};
    use crate::analysis::fft::AudioBuffer;
    use crate::error::ExportError;

    pub fn export_png(
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
        writer: impl Write,
    ) -> Result<(), ExportError> {
        let pixels = SoftwareRenderer::render(cache, audio, config, viewport);
        crate::render::export::encode_png(pixels, config.width, config.height, writer)
    }

    pub fn export_jpeg(
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
        quality: u8,
        writer: impl Write,
    ) -> Result<(), ExportError> {
        let pixels = SoftwareRenderer::render(cache, audio, config, viewport);
        crate::render::export::encode_jpeg(pixels, config.width, config.height, quality, writer)
    }

    pub fn thumbnail_bytes(
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        format: ImageFormat,
    ) -> Result<Vec<u8>, ExportError> {
        let viewport = Viewport::full(cache);
        let mut buf = Vec::new();
        match format {
            ImageFormat::Png => export_png(cache, audio, config, &viewport, &mut buf)?,
            ImageFormat::Jpeg(quality) => export_jpeg(cache, audio, config, &viewport, quality, &mut buf)?,
        }
        Ok(buf)
    }

    pub enum ImageFormat {
        Png,
        Jpeg(u8),
    }
}

#[cfg(feature = "audio-decode")]
pub async fn load_audio(
    source: AudioSource,
    params: AnalysisParams,
) -> Result<(AudioBuffer, FftCache), Error> {
    use decode::AudioSource;

    let buffer = match source {
        #[cfg(not(target_arch = "wasm32"))]
        AudioSource::File(path) => {
            decode::symphonia::decode_file(&path)?
        }
        AudioSource::Bytes(data) => {
            decode::symphonia::decode_bytes(data)?
        }
        AudioSource::RawSamples { samples, sample_rate } => {
            AudioBuffer { samples, sample_rate }
        }
    };

    let cache = compute_cache(&buffer, params)?;
    Ok((buffer, cache))
}

pub fn cache_from_frames(
    frames: Vec<FftFrame>,
    mel_frames: Option<Vec<MelFrame>>,
    params: AnalysisParams,
    sample_rate: u32,
) -> FftCache {
    let duration_secs = frames
        .last()
        .map(|f| f.time_secs as f64 + params.hop_size as f64 / sample_rate as f64)
        .unwrap_or(0.0);

    FftCache {
        params,
        sample_rate,
        num_channels: 1,
        frames,
        mel_frames,
        content_hash: 0,
        duration_secs,
    }
}
