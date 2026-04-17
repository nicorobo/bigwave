use crate::analysis::fft::AudioBuffer;
use crate::render::{RenderConfig, Viewport, WaveformStyle};

pub fn render(
    pixels: &mut [u8],
    audio: &AudioBuffer,
    config: &RenderConfig,
    viewport: &Viewport,
    style: WaveformStyle,
) {
    let w = config.width as usize;
    let h = pixels.len() / (w * 4);

    let sr = audio.sample_rate as f32;
    let start_sample = (viewport.time_range.start * sr) as usize;
    let end_sample = ((viewport.time_range.end * sr) as usize).min(audio.samples.len());

    if end_sample <= start_sample {
        return;
    }

    let samples = &audio.samples[start_sample..end_sample];
    let samples_per_col = (samples.len() as f32 / w as f32).max(1.0);

    let foreground = match style {
        WaveformStyle::Monochrome | WaveformStyle::Gradient | WaveformStyle::Mirrored => {
            [255u8, 255, 255, 255]
        }
    };

    for col in 0..w {
        let s0 = (col as f32 * samples_per_col) as usize;
        let s1 = ((col + 1) as f32 * samples_per_col) as usize;
        let s1 = s1.min(samples.len());

        let (peak_min, peak_max) = samples[s0..s1]
            .iter()
            .fold((0.0_f32, 0.0_f32), |(mn, mx), &s| (mn.min(s), mx.max(s)));

        let cy = h as f32 / 2.0;
        let amplitude = h as f32 / 2.0;

        let y_top = ((cy - peak_max * amplitude) as usize).min(h - 1);
        let y_bot = ((cy - peak_min * amplitude) as usize).min(h - 1);

        for row in y_top..=y_bot {
            let idx = (row * w + col) * 4;
            if idx + 3 < pixels.len() {
                pixels[idx..idx + 4].copy_from_slice(&foreground);
            }
        }
    }
}
