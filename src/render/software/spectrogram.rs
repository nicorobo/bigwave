use crate::analysis::cache::FftCache;
use crate::analysis::normalize::NormalizationStrategy;
use crate::render::{RenderConfig, Viewport};

pub fn render(
    pixels: &mut [u8],
    cache: &FftCache,
    config: &RenderConfig,
    viewport: &Viewport,
    row_offset: usize,
    height: usize,
) {
    let mel_frames = match &cache.mel_frames {
        Some(f) => f,
        None => return,
    };

    let w = config.width as usize;

    let frames: Vec<_> = mel_frames
        .iter()
        .filter(|f| {
            f.time_secs >= viewport.time_range.start && f.time_secs < viewport.time_range.end
        })
        .collect();

    if frames.is_empty() || height == 0 {
        return;
    }

    let num_bands = frames[0].energies.len();

    // Gather all energies for global normalization
    let global_peak = frames
        .iter()
        .flat_map(|f| f.energies.iter())
        .cloned()
        .fold(0.0_f32, f32::max);

    for col in 0..w {
        let frame_idx = (col * frames.len() / w).min(frames.len() - 1);
        let frame = frames[frame_idx];

        let mut energies = frame.energies.clone();

        match &config.normalization {
            NormalizationStrategy::PerFrame => NormalizationStrategy::apply_per_frame(&mut energies),
            NormalizationStrategy::Global => NormalizationStrategy::apply_global(&mut energies, global_peak),
            NormalizationStrategy::LogDb { ref_magnitude, floor_db } => {
                NormalizationStrategy::apply_log_db(&mut energies, *ref_magnitude, *floor_db)
            }
            NormalizationStrategy::Custom(f) => f(&mut energies),
        }

        for row in 0..height {
            // Mel bands: row 0 = top of image = highest frequency
            let band_idx = (num_bands - 1).saturating_sub(row * num_bands / height);
            let t = energies[band_idx].clamp(0.0, 1.0);
            let rgba = config.color_map.map(t);

            let pixel_row = row_offset + row;
            let idx = (pixel_row * w + col) * 4;
            if idx + 3 < pixels.len() {
                pixels[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
    }
}
