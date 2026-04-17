#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WindowFunction {
    Hann,
    Hamming,
    Blackman,
    Rectangular,
}

impl WindowFunction {
    /// Returns a window of `size` samples normalised so the peak is 1.0.
    pub fn coefficients(self, size: usize) -> Vec<f32> {
        let n = size as f64;
        (0..size)
            .map(|i| {
                let x = i as f64;
                match self {
                    Self::Hann => {
                        0.5 * (1.0 - (2.0 * std::f64::consts::PI * x / (n - 1.0)).cos()) as f32
                    }
                    Self::Hamming => {
                        (0.54 - 0.46 * (2.0 * std::f64::consts::PI * x / (n - 1.0)).cos()) as f32
                    }
                    Self::Blackman => {
                        let a0 = 0.42;
                        let a1 = 0.5;
                        let a2 = 0.08;
                        (a0 - a1 * (2.0 * std::f64::consts::PI * x / (n - 1.0)).cos()
                            + a2 * (4.0 * std::f64::consts::PI * x / (n - 1.0)).cos())
                            as f32
                    }
                    Self::Rectangular => 1.0,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn hann_endpoints_zero() {
        let w = WindowFunction::Hann.coefficients(1024);
        assert_relative_eq!(w[0], 0.0, epsilon = 1e-6);
    }

    #[test]
    fn rectangular_all_ones() {
        let w = WindowFunction::Rectangular.coefficients(64);
        assert!(w.iter().all(|&v| (v - 1.0).abs() < 1e-6));
    }

    #[test]
    fn hamming_dc_coherent_gain() {
        let w = WindowFunction::Hamming.coefficients(1024);
        let mean: f32 = w.iter().sum::<f32>() / w.len() as f32;
        assert_relative_eq!(mean, 0.54, epsilon = 0.01);
    }
}
