use bigwave::{AnalysisParams, AudioBuffer, RenderConfig, Viewport, WindowFunction, compute_cache};
use bigwave::analysis::NormalizationStrategy;
use bigwave::render::software::SoftwareRenderer;
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use std::f32::consts::PI;

fn sine_buffer(freq: f32, sample_rate: u32, duration_secs: f32) -> AudioBuffer {
    let n = (sample_rate as f32 * duration_secs) as usize;
    let samples: Vec<f32> = (0..n)
        .map(|i| (2.0 * PI * freq * i as f32 / sample_rate as f32).sin())
        .collect();
    AudioBuffer { samples, sample_rate }
}

fn bench_compute_cache(c: &mut Criterion) {
    let buf = sine_buffer(440.0, 44100, 3.0);
    let mut group = c.benchmark_group("compute_cache");
    for fft_size in [512usize, 1024, 2048, 4096] {
        let params = AnalysisParams {
            fft_size,
            hop_size: fft_size / 4,
            window: WindowFunction::Hann,
            mel_bands: Some(128),
            mel_freq_min: 20.0,
            mel_freq_max: None,
        };
        group.bench_with_input(BenchmarkId::from_parameter(fft_size), &params, |b, p| {
            b.iter(|| compute_cache(&buf, p.clone()).unwrap())
        });
    }
    group.finish();
}

fn bench_software_render(c: &mut Criterion) {
    let buf = sine_buffer(440.0, 44100, 3.0);
    let cache = compute_cache(&buf, AnalysisParams::default()).unwrap();
    let viewport = Viewport::full(&cache);

    let mut group = c.benchmark_group("software_render");

    let spec_config = RenderConfig {
        normalization: NormalizationStrategy::LogDb { ref_magnitude: 1.0, floor_db: -80.0 },
        ..RenderConfig::default()
    };
    group.bench_function("spectrogram_logdb", |b| {
        b.iter(|| SoftwareRenderer::render(&cache, &buf, &spec_config, &viewport))
    });

    let per_frame_config = RenderConfig {
        normalization: NormalizationStrategy::PerFrame,
        ..RenderConfig::default()
    };
    group.bench_function("spectrogram_per_frame", |b| {
        b.iter(|| SoftwareRenderer::render(&cache, &buf, &per_frame_config, &viewport))
    });

    group.finish();
}

fn bench_normalization(c: &mut Criterion) {
    let buf = sine_buffer(440.0, 44100, 3.0);
    let cache = compute_cache(&buf, AnalysisParams::default()).unwrap();
    let frames = cache.mel_frames.as_ref().unwrap();
    let sample = frames[0].energies.clone();

    let mut group = c.benchmark_group("normalization");
    group.bench_function("log_db", |b| {
        b.iter(|| {
            let mut v = sample.clone();
            NormalizationStrategy::apply_log_db(&mut v, 1.0, -80.0);
            v
        })
    });
    group.bench_function("per_frame", |b| {
        b.iter(|| {
            let mut v = sample.clone();
            NormalizationStrategy::apply_per_frame(&mut v);
            v
        })
    });
    group.finish();
}

criterion_group!(benches, bench_compute_cache, bench_software_render, bench_normalization);
criterion_main!(benches);
