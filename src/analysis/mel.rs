/// HTK mel scale: mel = 2595 * log10(1 + hz/700).
pub fn hz_to_mel(hz: f32) -> f32 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

pub fn mel_to_hz(mel: f32) -> f32 {
    700.0 * (10.0_f32.powf(mel / 2595.0) - 1.0)
}

/// Triangular mel filterbank weights.
///
/// Returns a matrix of shape `[mel_bands][num_bins]`, each row summing to some
/// positive value (not normalised to 1 — caller decides normalisation).
pub fn build_filterbank(
    mel_bands: usize,
    fft_size: usize,
    sample_rate: u32,
    freq_min: f32,
    freq_max: f32,
) -> Vec<Vec<f32>> {
    let num_bins = fft_size / 2 + 1;
    let mel_min = hz_to_mel(freq_min);
    let mel_max = hz_to_mel(freq_max);

    // mel_bands + 2 evenly-spaced mel-scale points (includes lower and upper edge)
    let mel_points: Vec<f32> = (0..=(mel_bands + 1))
        .map(|i| mel_min + i as f32 * (mel_max - mel_min) / (mel_bands + 1) as f32)
        .collect();
    let hz_points: Vec<f32> = mel_points.iter().map(|&m| mel_to_hz(m)).collect();

    // Convert Hz points to nearest FFT bin
    let bin_points: Vec<usize> = hz_points
        .iter()
        .map(|&hz| {
            ((hz * fft_size as f32 / sample_rate as f32).round() as usize).min(num_bins - 1)
        })
        .collect();

    let mut filters = vec![vec![0.0f32; num_bins]; mel_bands];
    for m in 0..mel_bands {
        let left = bin_points[m];
        let center = bin_points[m + 1];
        let right = bin_points[m + 2];

        for k in left..=center {
            if center > left {
                filters[m][k] = (k - left) as f32 / (center - left) as f32;
            }
        }
        for k in center..=right {
            if right > center {
                filters[m][k] = (right - k) as f32 / (right - center) as f32;
            }
        }
    }
    filters
}

/// Apply precomputed filterbank to a single frame's linear magnitudes.
pub fn apply_filterbank(magnitudes: &[f32], filters: &[Vec<f32>]) -> Vec<f32> {
    filters
        .iter()
        .map(|row| {
            row.iter()
                .zip(magnitudes.iter())
                .map(|(&w, &m)| w * m)
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn mel_hz_roundtrip() {
        for hz in [20.0_f32, 440.0, 1000.0, 8000.0, 20000.0] {
            assert_relative_eq!(mel_to_hz(hz_to_mel(hz)), hz, epsilon = 0.01);
        }
    }

    #[test]
    fn filterbank_shape() {
        let filters = build_filterbank(128, 2048, 44100, 20.0, 22050.0);
        assert_eq!(filters.len(), 128);
        assert!(filters.iter().all(|row| row.len() == 1025));
    }

    #[test]
    fn filterbank_non_negative() {
        let filters = build_filterbank(40, 1024, 44100, 20.0, 8000.0);
        for row in &filters {
            assert!(row.iter().all(|&v| v >= 0.0));
        }
    }

    #[test]
    fn filterbank_each_band_has_nonzero_weights() {
        let filters = build_filterbank(40, 2048, 44100, 20.0, 22050.0);
        for (i, row) in filters.iter().enumerate() {
            let sum: f32 = row.iter().sum();
            assert!(sum > 0.0, "band {i} has all-zero weights");
        }
    }
}
