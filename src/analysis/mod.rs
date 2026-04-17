pub mod cache;
pub mod fft;
pub mod mel;
pub mod normalize;
pub mod window;

pub use cache::{FftCache, FftFrame, MelFrame};
pub use normalize::NormalizationStrategy;
pub use window::WindowFunction;

/// Parameters that fully describe an STFT analysis run.
///
/// Identical params + identical audio → identical `FftCache`. The `content_hash`
/// on `FftCache` encodes both, so callers can detect staleness without re-running.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnalysisParams {
    /// Must be a power of two. Typical: 1024, 2048, 4096.
    pub fft_size: usize,
    /// Samples between successive STFT frames. Must be < `fft_size`.
    pub hop_size: usize,
    pub window: WindowFunction,
    /// `None` skips mel filterbank computation; `Some(n)` computes `n` mel bands.
    pub mel_bands: Option<usize>,
    /// Lower bound of mel filterbank in Hz.
    pub mel_freq_min: f32,
    /// Upper bound of mel filterbank in Hz. `None` = Nyquist.
    pub mel_freq_max: Option<f32>,
}

impl Default for AnalysisParams {
    fn default() -> Self {
        Self {
            fft_size: 2048,
            hop_size: 512,
            window: WindowFunction::Hann,
            mel_bands: Some(128),
            mel_freq_min: 20.0,
            mel_freq_max: None,
        }
    }
}
