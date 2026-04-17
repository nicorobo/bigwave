use crate::render::color::ColorMap;
use crate::analysis::normalize::NormalizationStrategy;

#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub width: u32,
    pub height: u32,
    pub mode: VisualizationMode,
    pub color_map: ColorMap,
    pub normalization: NormalizationStrategy,
    pub background: [u8; 4],
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            width: 1024,
            height: 256,
            mode: VisualizationMode::MelSpectrogram,
            color_map: ColorMap::Viridis,
            normalization: NormalizationStrategy::LogDb {
                ref_magnitude: 1.0,
                floor_db: -80.0,
            },
            background: [0, 0, 0, 255],
        }
    }
}

#[derive(Debug, Clone)]
pub enum VisualizationMode {
    Waveform(WaveformStyle),
    MelSpectrogram,
    Combined { waveform_fraction: f32 },
}

#[derive(Debug, Clone, Copy)]
pub enum WaveformStyle {
    Monochrome,
    Gradient,
    Mirrored,
}
