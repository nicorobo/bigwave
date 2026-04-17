pub mod color;
pub mod config;
pub mod software;

#[cfg(feature = "export")]
pub mod export;

#[cfg(feature = "gpu")]
pub mod gpu;

pub use config::{RenderConfig, VisualizationMode, WaveformStyle};
pub use color::ColorMap;

use std::ops::Range;
use crate::analysis::cache::FftCache;

#[derive(Debug, Clone)]
pub struct Viewport {
    /// Seconds — which frames to include.
    pub time_range: Range<f32>,
    /// Hz — which bins/bands to display.
    pub freq_range: Range<f32>,
}

impl Viewport {
    pub fn full(cache: &FftCache) -> Self {
        Self {
            time_range: 0.0..cache.duration_secs as f32,
            freq_range: 0.0..cache.nyquist_hz(),
        }
    }
}
