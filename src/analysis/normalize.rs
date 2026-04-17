#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NormalizationStrategy {
    /// Divide each frame by its own peak magnitude.
    PerFrame,
    /// Divide all frames by the global peak magnitude across the cache.
    Global,
    /// Convert to dB: 20*log10(mag / ref), clamped to `floor_db`.
    LogDb { ref_magnitude: f32, floor_db: f32 },
}

impl NormalizationStrategy {
    /// Normalize a mutable slice of magnitudes using per-frame peak.
    pub fn apply_per_frame(magnitudes: &mut [f32]) {
        let peak = magnitudes.iter().cloned().fold(0.0_f32, f32::max);
        if peak > 0.0 {
            magnitudes.iter_mut().for_each(|v| *v /= peak);
        }
    }

    /// Normalize a mutable slice of magnitudes using a supplied global peak.
    pub fn apply_global(magnitudes: &mut [f32], global_peak: f32) {
        if global_peak > 0.0 {
            magnitudes.iter_mut().for_each(|v| *v /= global_peak);
        }
    }

    /// Convert linear magnitude to dB, clamped to `floor_db`, scaled to [0, 1].
    pub fn apply_log_db(magnitudes: &mut [f32], ref_magnitude: f32, floor_db: f32) {
        let range = -floor_db;
        magnitudes.iter_mut().for_each(|v| {
            let db = 20.0 * ((*v / ref_magnitude).max(1e-10)).log10();
            *v = ((db - floor_db) / range).clamp(0.0, 1.0);
        });
    }
}
