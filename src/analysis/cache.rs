use std::ops::Range;
use crate::analysis::AnalysisParams;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FftFrame {
    pub time_secs: f32,
    /// Raw linear magnitudes; len = fft_size / 2 + 1.
    pub magnitudes: Vec<f32>,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MelFrame {
    pub time_secs: f32,
    /// Raw linear energies; len = mel_bands.
    pub energies: Vec<f32>,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FftCache {
    pub params: AnalysisParams,
    pub sample_rate: u32,
    /// Always 1: analysis is performed on a mono mix.
    pub num_channels: u16,
    pub frames: Vec<FftFrame>,
    pub mel_frames: Option<Vec<MelFrame>>,
    /// xxHash of (raw_samples_bytes || params_bytes) — for caller staleness detection.
    pub content_hash: u64,
    pub duration_secs: f64,
}

impl FftCache {
    /// Number of linear frequency bins per frame (`fft_size / 2 + 1`).
    pub fn num_bins(&self) -> usize {
        self.params.fft_size / 2 + 1
    }

    /// Nyquist frequency in Hz.
    pub fn nyquist_hz(&self) -> f32 {
        self.sample_rate as f32 / 2.0
    }

    /// Frequency in Hz for a given linear bin index.
    pub fn bin_to_hz(&self, bin: usize) -> f32 {
        bin as f32 * self.sample_rate as f32 / self.params.fft_size as f32
    }

    /// Bin index (clamped) for a given frequency in Hz.
    pub fn hz_to_bin(&self, hz: f32) -> usize {
        let bin = (hz * self.params.fft_size as f32 / self.sample_rate as f32).round() as usize;
        bin.min(self.num_bins() - 1)
    }

    /// Frames whose `time_secs` falls within `range`.
    pub fn frames_in_range(&self, range: &Range<f32>) -> &[FftFrame] {
        let start = self
            .frames
            .partition_point(|f| f.time_secs < range.start);
        let end = self
            .frames
            .partition_point(|f| f.time_secs < range.end);
        &self.frames[start..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisParams, WindowFunction};

    fn make_cache(fft_size: usize, sample_rate: u32) -> FftCache {
        FftCache {
            params: AnalysisParams {
                fft_size,
                hop_size: fft_size / 4,
                window: WindowFunction::Hann,
                mel_bands: None,
                mel_freq_min: 20.0,
                mel_freq_max: None,
            },
            sample_rate,
            num_channels: 1,
            frames: vec![],
            mel_frames: None,
            content_hash: 0,
            duration_secs: 0.0,
        }
    }

    #[test]
    fn bin_hz_roundtrip() {
        let cache = make_cache(2048, 44100);
        let hz = 440.0_f32;
        let bin = cache.hz_to_bin(hz);
        let recovered = cache.bin_to_hz(bin);
        // Within one bin width
        assert!((recovered - hz).abs() < cache.sample_rate as f32 / cache.params.fft_size as f32 + 1.0);
    }

    #[test]
    fn num_bins_formula() {
        let cache = make_cache(1024, 44100);
        assert_eq!(cache.num_bins(), 513);
    }

    #[test]
    fn nyquist() {
        let cache = make_cache(2048, 44100);
        assert_eq!(cache.nyquist_hz(), 22050.0);
    }
}
