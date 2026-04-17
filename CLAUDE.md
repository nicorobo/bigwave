# Bigwave — Claude Working Notes

## Project Overview

**Bigwave** is a Rust audio visualization library (crate name: `bigwave`). It provides
waveform and mel-frequency spectrogram rendering across three targets: native desktop (wgpu),
WebAssembly/browser canvas, and offscreen image export (PNG/JPEG thumbnails for DB storage).

The library separates concerns cleanly: an analysis layer (FFT, mel filterbanks) produces an
`FftCache`; a rendering layer consumes it. The cache is computed once and reused for all
zoom, re-render, and settings changes — never recomputed downstream.

Full architecture and design rationale: see `ARCHITECTURE.md`.

---

## Current Status

**Phase: Phase 4 (WASM target) not yet started.**

### Build Phases

| Phase | Description | Status |
|---|---|---|
| 1 | Core analysis: FFT, mel filterbank, `FftCache`, serde, unit tests | Complete |
| 2 | CPU rendering + image export: `SoftwareRenderer`, waveform, spectrogram, PNG/JPEG export | Complete |
| 3 | GPU rendering (native): `wgpu` pipelines, WGSL shaders, `examples/native_viewer` | Complete |
| 4 | WASM target: `wasm-bindgen` entry points, canvas surface, WASM build + browser tests | Not started |
| 5 | Polish: all normalization strategies, remaining color maps, zoom in examples, benchmarks, v0.1.0 | Not started |

---

## Tech Stack

- **Language**: Rust 2021 edition
- **FFT**: `realfft` (wraps `rustfft`) — pure Rust, WASM-compatible
- **Audio decode**: `symphonia` — pure Rust, no C deps, MP3/FLAC/WAV/OGG/AAC
- **GPU**: `wgpu` — cross-platform (Vulkan/Metal/DX12 + WebGPU/WebGL2)
- **Parallelism**: `rayon` (CPU analysis); async only at I/O boundary
- **Image export**: `image` crate — PNG + JPEG
- **Cache hash**: `twox-hash` (xxHash)
- **Serde backend**: `bincode` v2 (behind `serde` feature flag)
- **WASM stack**: `wasm-bindgen`, `web-sys`, `wasm-bindgen-futures`

---

## Feature Flags

```toml
default      = ["audio-decode", "export"]
gpu          = wgpu
export       = image crate
audio-decode = symphonia
serde        = serde + bincode
wasm         = wasm-bindgen stack (default WASM uses WebGL2)
wasm-threads = wasm + wasm-bindgen-rayon (requires SharedArrayBuffer headers)
wasm-webgpu  = wasm + wgpu WebGPU backend (opt-in)
```

---

## Key Architectural Constraints

- **No window ownership**: Library never depends on `winit` or `egui`. Callers provide
  `wgpu::SurfaceTexture` or `wgpu::Texture`. Embeddable in any UI framework.
- **Raw magnitudes in cache**: `FftCache` stores raw linear magnitudes. Normalization is
  applied at render time so one cache serves multiple `RenderConfig` values.
- **Zoom never re-analyzes**: `Viewport { time_range: Range<f32>, freq_range: Range<f32> }`
  slices the existing cache at render time.
- **Waveform uses raw samples**: Waveform rendering reads `AudioBuffer` PCM (peak envelope),
  not FFT data. FFT cache is for spectrogram only.
- **`f32` samples only at boundary**: `AudioSource::RawSamples` accepts `f32` normalized
  `[-1.0, 1.0]`. Callers convert from `i16`/`i32` before passing in.
- **WASM jank is caller's problem**: `compute_cache` is sync on WASM. Callers who need
  non-blocking behavior wrap it in a Web Worker.

---

## Open Questions

1. **`cache_is_valid` helper**: Expose
   `cache_is_valid(cache: &FftCache, buffer: &AudioBuffer, params: &AnalysisParams) -> bool`
   to help callers detect stale caches, or leave it entirely to them?

---

## Working Conventions

- Prefer editing existing files over creating new ones
- No comments unless the WHY is non-obvious
- No trailing summaries in responses — the diff speaks for itself
- Test correctness against known reference values (e.g. 440 Hz sine peak bin, HTK mel filterbank)
- GPU offscreen render must be pixel-comparable to CPU software render (within float tolerance)
- `cargo doc` warnings must be zero before any phase is marked complete
