use std::hash::Hasher;
use twox_hash::XxHash64;

use crate::analysis::{
    cache::{FftCache, FftFrame, MelFrame},
    mel::{apply_filterbank, build_filterbank},
    AnalysisParams,
};
use crate::error::AnalysisError;

pub struct AudioBuffer {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl AudioBuffer {
    pub fn duration_secs(&self) -> f64 {
        self.samples.len() as f64 / self.sample_rate as f64
    }
}

pub fn compute_cache(
    buffer: &AudioBuffer,
    params: AnalysisParams,
) -> Result<FftCache, AnalysisError> {
    if buffer.samples.is_empty() {
        return Err(AnalysisError::EmptyBuffer);
    }
    if !params.fft_size.is_power_of_two() {
        return Err(AnalysisError::InvalidFftSize(params.fft_size));
    }
    if params.hop_size == 0 || params.hop_size >= params.fft_size {
        return Err(AnalysisError::InvalidHopSize);
    }
    if params.mel_bands == Some(0) {
        return Err(AnalysisError::InvalidMelBands);
    }

    let window_coeffs = params.window.coefficients(params.fft_size);
    let content_hash = hash_content(&buffer.samples, &params);

    let mut planner = realfft::RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(params.fft_size);

    let nyquist = buffer.sample_rate as f32 / 2.0;
    let mel_freq_max = params.mel_freq_max.unwrap_or(nyquist);
    let filters = params.mel_bands.map(|bands| {
        build_filterbank(bands, params.fft_size, buffer.sample_rate, params.mel_freq_min, mel_freq_max)
    });

    let samples = &buffer.samples;
    let hop = params.hop_size;
    let fft_size = params.fft_size;
    let sr = buffer.sample_rate as f32;

    #[cfg(all(not(target_arch = "wasm32"), feature = "rayon"))]
    let frame_iter = {
        use rayon::prelude::*;
        let starts: Vec<usize> = (0..)
            .map(|i| i * hop)
            .take_while(|&s| s + fft_size <= samples.len())
            .collect();
        starts
            .into_par_iter()
            .map(|start| compute_frame(start, samples, &window_coeffs, &fft, fft_size, sr, filters.as_deref()))
            .collect::<Result<Vec<_>, _>>()?
    };

    #[cfg(any(target_arch = "wasm32", not(feature = "rayon")))]
    let frame_iter = {
        let mut results = Vec::new();
        let mut start = 0;
        while start + fft_size <= samples.len() {
            results.push(compute_frame(start, samples, &window_coeffs, &fft, fft_size, sr, filters.as_deref())?);
            start += hop;
        }
        results
    };

    let (frames, mel_frames): (Vec<FftFrame>, Vec<Option<MelFrame>>) = frame_iter
        .into_iter()
        .map(|(f, m)| (f, m))
        .unzip();

    let mel_frames: Option<Vec<MelFrame>> = if filters.is_some() {
        Some(mel_frames.into_iter().map(|m| m.unwrap()).collect())
    } else {
        None
    };

    Ok(FftCache {
        sample_rate: buffer.sample_rate,
        num_channels: 1,
        duration_secs: buffer.duration_secs(),
        content_hash,
        frames,
        mel_frames,
        params,
    })
}

fn compute_frame(
    start: usize,
    samples: &[f32],
    window: &[f32],
    fft: &std::sync::Arc<dyn realfft::RealToComplex<f32>>,
    fft_size: usize,
    sample_rate: f32,
    filters: Option<&[Vec<f32>]>,
) -> Result<(FftFrame, Option<MelFrame>), AnalysisError> {
    let mut input: Vec<f32> = samples[start..start + fft_size]
        .iter()
        .zip(window.iter())
        .map(|(&s, &w)| s * w)
        .collect();

    let mut spectrum = fft.make_output_vec();
    fft.process(&mut input, &mut spectrum)
        .map_err(|e| AnalysisError::Fft(e.to_string()))?;

    let scale = 1.0 / fft_size as f32;
    let magnitudes: Vec<f32> = spectrum.iter().map(|c| c.norm() * scale).collect();

    let time_secs = start as f32 / sample_rate;
    let mel_frame = filters.map(|f| MelFrame {
        time_secs,
        energies: apply_filterbank(&magnitudes, f),
    });

    Ok((FftFrame { time_secs, magnitudes }, mel_frame))
}

/// Returns `true` if `cache` was produced from `buffer` with `params` and is still current.
///
/// Recomputes the content hash and compares it against `cache.content_hash`. This is the
/// canonical staleness check — callers can use it before deciding whether to re-run
/// [`compute_cache`].
pub fn cache_is_valid(cache: &FftCache, buffer: &AudioBuffer, params: &AnalysisParams) -> bool {
    cache.sample_rate == buffer.sample_rate
        && cache.params == *params
        && hash_content(&buffer.samples, params) == cache.content_hash
}

fn hash_content(samples: &[f32], params: &AnalysisParams) -> u64 {
    let mut hasher = XxHash64::with_seed(0);
    let bytes = bytemuck_samples(samples);
    hasher.write(bytes);
    // Hash params fields deterministically
    hasher.write_usize(params.fft_size);
    hasher.write_usize(params.hop_size);
    hasher.write_u8(params.window as u8);
    if let Some(bands) = params.mel_bands {
        hasher.write_usize(bands);
    }
    hasher.write_u32(params.mel_freq_min.to_bits());
    if let Some(max) = params.mel_freq_max {
        hasher.write_u32(max.to_bits());
    }
    hasher.finish()
}

fn bytemuck_samples(samples: &[f32]) -> &[u8] {
    // SAFETY: f32 is Pod; reinterpreting as bytes for hashing is safe.
    unsafe {
        std::slice::from_raw_parts(
            samples.as_ptr() as *const u8,
            samples.len() * std::mem::size_of::<f32>(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisParams, WindowFunction};
    use std::f32::consts::PI;

    fn sine_buffer(freq: f32, sample_rate: u32, duration_secs: f32) -> AudioBuffer {
        let n = (sample_rate as f32 * duration_secs) as usize;
        let samples: Vec<f32> = (0..n)
            .map(|i| (2.0 * PI * freq * i as f32 / sample_rate as f32).sin())
            .collect();
        AudioBuffer { samples, sample_rate }
    }

    #[test]
    fn sine_440_peak_bin() {
        // 440 Hz sine should have its peak near bin 440*fft_size/sr
        let fft_size = 4096;
        let sr = 44100_u32;
        let buf = sine_buffer(440.0, sr, 2.0);
        let params = AnalysisParams {
            fft_size,
            hop_size: fft_size / 4,
            window: WindowFunction::Hann,
            mel_bands: None,
            mel_freq_min: 20.0,
            mel_freq_max: None,
        };
        let cache = compute_cache(&buf, params).unwrap();
        let expected_bin = (440.0 * fft_size as f32 / sr as f32).round() as usize;
        // Check every frame's peak is at or near expected bin
        for frame in &cache.frames {
            let peak_bin = frame
                .magnitudes
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .unwrap()
                .0;
            assert!(
                (peak_bin as isize - expected_bin as isize).abs() <= 1,
                "peak bin {peak_bin} expected ~{expected_bin}"
            );
        }
    }

    #[test]
    fn hash_changes_with_samples() {
        let buf1 = sine_buffer(440.0, 44100, 0.1);
        let buf2 = sine_buffer(880.0, 44100, 0.1);
        let params = AnalysisParams::default();
        let h1 = compute_cache(&buf1, params.clone()).unwrap().content_hash;
        let h2 = compute_cache(&buf2, params).unwrap().content_hash;
        assert_ne!(h1, h2);
    }

    #[test]
    fn mel_frames_count_matches_fft_frames() {
        let buf = sine_buffer(440.0, 44100, 0.5);
        let params = AnalysisParams {
            mel_bands: Some(64),
            ..AnalysisParams::default()
        };
        let cache = compute_cache(&buf, params).unwrap();
        let mel = cache.mel_frames.unwrap();
        assert_eq!(mel.len(), cache.frames.len());
    }

    #[test]
    fn empty_buffer_error() {
        let buf = AudioBuffer { samples: vec![], sample_rate: 44100 };
        assert!(compute_cache(&buf, AnalysisParams::default()).is_err());
    }

    #[test]
    fn invalid_fft_size_error() {
        let buf = sine_buffer(440.0, 44100, 0.1);
        let params = AnalysisParams { fft_size: 1000, ..AnalysisParams::default() };
        assert!(compute_cache(&buf, params).is_err());
    }
}
