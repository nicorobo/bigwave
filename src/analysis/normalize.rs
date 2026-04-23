/// How linear magnitudes are scaled to [0, 1] at render time.
///
/// The `FftCache` always stores raw linear values; normalization is applied per render call.
#[derive(Debug, Clone)]
pub enum NormalizationStrategy {
    /// Divide each frame by its own peak magnitude.
    PerFrame,
    /// Divide all frames by the global peak magnitude across the cache.
    Global,
    /// Convert to dB: `20 * log10(mag / ref_magnitude)`, clamped to `floor_db`, then scaled to [0, 1].
    LogDb { ref_magnitude: f32, floor_db: f32 },
    /// Caller-supplied function applied to each frame's magnitude slice in-place.
    ///
    /// Values must be left in [0, 1] after the call. Cannot be serialized; attempting to
    /// serialize a `Custom` value with the `serde` feature will return an error.
    Custom(fn(&mut [f32])),
}

impl PartialEq for NormalizationStrategy {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::PerFrame, Self::PerFrame) => true,
            (Self::Global, Self::Global) => true,
            (Self::LogDb { ref_magnitude: r1, floor_db: f1 },
             Self::LogDb { ref_magnitude: r2, floor_db: f2 }) => r1 == r2 && f1 == f2,
            (Self::Custom(a), Self::Custom(b)) => (*a as usize) == (*b as usize),
            _ => false,
        }
    }
}

impl NormalizationStrategy {
    /// Normalize a mutable slice using per-frame peak (scales to [0, 1]).
    pub fn apply_per_frame(magnitudes: &mut [f32]) {
        let peak = magnitudes.iter().cloned().fold(0.0_f32, f32::max);
        if peak > 0.0 {
            magnitudes.iter_mut().for_each(|v| *v /= peak);
        }
    }

    /// Normalize a mutable slice using a supplied global peak.
    pub fn apply_global(magnitudes: &mut [f32], global_peak: f32) {
        if global_peak > 0.0 {
            magnitudes.iter_mut().for_each(|v| *v /= global_peak);
        }
    }

    /// Convert linear magnitude to dB, clamp to `floor_db`, scale to [0, 1].
    pub fn apply_log_db(magnitudes: &mut [f32], ref_magnitude: f32, floor_db: f32) {
        let range = -floor_db;
        magnitudes.iter_mut().for_each(|v| {
            let db = 20.0 * ((*v / ref_magnitude).max(1e-10)).log10();
            *v = ((db - floor_db) / range).clamp(0.0, 1.0);
        });
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for NormalizationStrategy {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        #[derive(serde::Serialize)]
        enum Helper {
            PerFrame,
            Global,
            LogDb { ref_magnitude: f32, floor_db: f32 },
        }
        match self {
            Self::PerFrame => Helper::PerFrame.serialize(s),
            Self::Global => Helper::Global.serialize(s),
            Self::LogDb { ref_magnitude, floor_db } => Helper::LogDb {
                ref_magnitude: *ref_magnitude,
                floor_db: *floor_db,
            }
            .serialize(s),
            Self::Custom(_) => Err(S::Error::custom(
                "NormalizationStrategy::Custom cannot be serialized",
            )),
        }
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for NormalizationStrategy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        enum Helper {
            PerFrame,
            Global,
            LogDb { ref_magnitude: f32, floor_db: f32 },
        }
        Helper::deserialize(d).map(|h| match h {
            Helper::PerFrame => Self::PerFrame,
            Helper::Global => Self::Global,
            Helper::LogDb { ref_magnitude, floor_db } => Self::LogDb {
                ref_magnitude,
                floor_db,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_frame_normalizes_to_one() {
        let mut v = vec![0.0, 0.5, 1.0, 2.0];
        NormalizationStrategy::apply_per_frame(&mut v);
        assert!((v[3] - 1.0).abs() < 1e-6);
        assert!((v[0]).abs() < 1e-6);
    }

    #[test]
    fn log_db_maps_ref_to_one() {
        let mut v = vec![1.0];
        NormalizationStrategy::apply_log_db(&mut v, 1.0, -80.0);
        assert!((v[0] - 1.0).abs() < 1e-4, "ref magnitude should map to 1.0, got {}", v[0]);
    }

    #[test]
    fn custom_is_applied() {
        fn zero_out(m: &mut [f32]) {
            m.iter_mut().for_each(|v| *v = 0.0);
        }
        let strat = NormalizationStrategy::Custom(zero_out);
        let mut v = vec![0.1, 0.5, 0.9];
        if let NormalizationStrategy::Custom(f) = strat {
            f(&mut v);
        }
        assert!(v.iter().all(|&x| x == 0.0));
    }
}
