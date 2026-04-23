# Bigwave / bigwave — Architecture & Design Document

> **Project name**: Bigwave  
> **Crate name**: `bigwave`  
> **Language**: Rust 2021 edition  
> **Status**: Phases 1–4 complete; Phase 5 (polish, v0.1.0) not yet started

---

## Overview

`bigwave` is a highly performant, ergonomic Rust library for audio visualization. It cleanly
separates audio analysis (FFT, mel filterbanks) from rendering, supports three output targets
(native desktop, WebAssembly/browser canvas, offscreen image export), and caches FFT results
so zoom, re-render, and setting changes never trigger recomputation.

The library is designed to be embedded in any UI framework — it does not own a window, event
loop, or async runtime. Callers provide surfaces; the library provides pixels.

---

## Crate Survey & Dependency Decisions

| Concern | Chosen Crate | Why | WASM? |
|---|---|---|---|
| FFT | `realfft` (wraps `rustfft`) | Real-valued input halves computation; pure Rust; SIMD-accelerated | ✅ |
| Audio decode | `symphonia` | Pure Rust, MP3/FLAC/WAV/OGG/AAC, no C deps | ✅ (with abstracted I/O) |
| Parallelism | `rayon` for CPU analysis | FFT is data-parallel; async adds overhead with no benefit here | ⚠️ opt-in via `wasm-threads` feature |
| Async runtime | `async` at I/O boundary only | `tokio::spawn_blocking` on native; `wasm-bindgen-futures` on WASM | — |
| GPU | `wgpu` | Cross-platform: Vulkan/Metal/DX12 + WebGPU/WebGL2 | ✅ |
| Image export | `image` crate | Pure Rust, PNG+JPEG, standard | ✅ |
| Cache hash | `twox-hash` | Fast non-cryptographic xxHash for content-based keying | ✅ |
| Serde backend | `bincode` v2 | Compact binary; well-known; behind `serde` feature flag | ✅ |
| WASM interop | `wasm-bindgen`, `web-sys`, `wasm-bindgen-futures`, `console_error_panic_hook` | Standard WASM stack | — |

### Notes

- **WASM threading**: Rayon on WASM requires `SharedArrayBuffer`, which needs
  `Cross-Origin-Opener-Policy: same-origin` + `Cross-Origin-Embedder-Policy: require-corp` headers
  (not available on GitHub Pages, etc.). Gate behind `wasm-threads` feature; default WASM build
  is single-threaded.
- **WebGPU vs WebGL2**: Default `wasm` feature targets WebGL2 via wgpu's `webgl` feature for
  broader browser support. `wasm-webgpu` feature opt-ins to WebGPU.
- **Window system**: Library has NO dependency on `winit` or `egui`. Caller owns the window and
  passes a `wgpu::SurfaceTexture` or `wgpu::Texture`. This keeps the library embeddable in any
  UI framework.
- **`fftw` rejected**: Requires C FFI, cannot target WASM.

---

## Architecture

### Layer Diagram

```
┌─────────────────────────────────────────────────────────┐
│  PUBLIC API  (lib.rs)                                    │
│  load_audio / compute_cache / cache_from_frames          │
│  RenderConfig builder  /  export_png / thumbnail_bytes   │
└──────────────────┬──────────────────────────────────────┘
                   │
       ┌───────────┴───────────┐
       │   ANALYSIS LAYER      │   (always compiled)
       │  fft.rs / mel.rs      │
       │  cache.rs / window.rs │
       └───────────┬───────────┘
                   │  &FftCache + &RenderConfig
       ┌───────────┴────────────────────┐
       │   RENDERING LAYER              │
       │  ┌──────────────┐ ┌─────────┐ │
       │  │ GPU Renderer │ │Software │ │
       │  │ (feature:gpu)│ │Renderer │ │
       │  └──────┬───────┘ └────┬────┘ │
       └─────────┼──────────────┼──────┘
                 │              │
       ┌─────────┴──────────────┴──────┐
       │   PLATFORM GLUE (RenderTarget) │
       │  NativeSurface / WasmCanvas /  │
       │  OffscreenTexture              │
       └────────────────────────────────┘
```

### Key Types

#### `FftCache`

The central value type. Computed once; reused for all rendering, zoom, and setting changes.
Stored raw linear magnitudes — normalization is always applied at render time, keeping the
cache reusable across different `RenderConfig` values.

```rust
pub struct FftCache {
    pub params: AnalysisParams,
    pub sample_rate: u32,
    pub num_channels: u16,        // always 1 (mono mix applied before analysis)
    pub frames: Vec<FftFrame>,    // one per STFT hop
    pub mel_frames: Option<Vec<MelFrame>>,
    pub content_hash: u64,        // xxHash(raw_samples_bytes || params_bytes)
    pub duration_secs: f64,
}

pub struct FftFrame {
    pub time_secs: f32,
    pub magnitudes: Vec<f32>,     // raw linear; len = fft_size/2 + 1
}

pub struct MelFrame {
    pub time_secs: f32,
    pub energies: Vec<f32>,       // raw linear; len = mel_bands
}
```

`content_hash` is for caller use (staleness detection in external storage). There is no global
cache registry inside the library — callers own the value.

#### `Viewport`

Zoom is a rendering concern only. The `FftCache` always holds the full analysis.

```rust
pub struct Viewport {
    pub time_range: Range<f32>,   // seconds — slices which FftFrames to include
    pub freq_range: Range<f32>,   // Hz — filters which bins/mel bands to display
}

impl Viewport {
    pub fn full(cache: &FftCache) -> Self;
}
```

Time zoom = include frames where `time_secs` falls in `time_range`.  
Frequency zoom = map Hz range to bin indices via `bin = freq * fft_size / sample_rate`.  
**Never triggers FFT recomputation.**

#### `RenderTarget` Trait

Abstracts the surface difference between native, WASM, and offscreen targets.

```rust
pub trait RenderTarget {
    fn texture_view(&self) -> &wgpu::TextureView;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn present(self);   // surface.present() for native; no-op for offscreen
}
```

Implementations: `NativeSurfaceTarget`, `OffscreenTarget`, `WasmCanvasTarget`.

#### `Renderer` (GPU)

```rust
pub struct Renderer { /* device, queue, waveform pipeline, spectrogram pipeline */ }

impl Renderer {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        surface_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError>;

    // Renders and calls surface_texture.present().
    pub fn render_to_surface(
        &self,
        surface_texture: wgpu::SurfaceTexture,
        cache: &FftCache,
        audio: &AudioBuffer,      // needed for waveform peak envelope
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Result<(), RenderError>;

    // Texture must have the same format used to create this Renderer.
    pub fn render_to_texture(
        &self,
        texture: &wgpu::Texture,
        cache: &FftCache,
        audio: &AudioBuffer,
        config: &RenderConfig,
        viewport: &Viewport,
    ) -> Result<(), RenderError>;
}
```

**Implementation note**: The design doc omitted `audio: &AudioBuffer` and `viewport: &Viewport`
from the GPU renderer signatures. Both are required: `audio` for waveform peak-envelope data,
`viewport` for time/frequency slicing. The actual implementation includes them.

**Prepare/draw split**: Each pipeline (`WaveformPipeline`, `SpectrogramPipeline`) has a
`prepare()` method that uploads GPU resources (textures, bind groups) and returns a
`Prepared*` struct, and a separate `draw()` method that records into an open `RenderPass`.
Resources are created before the render pass opens so their lifetimes satisfy the borrow
checker (`BindGroup` must outlive the `RenderPass` that references it).

**Shader approach**: Both pipelines use a full-screen quad (6 hardcoded vertices, no vertex
buffer). The fragment shader clips itself to the assigned pixel region via `discard`, which
enables Combined mode with two pipelines in one render pass without scissor state changes.

**Colormap**: Inline 16-point LUTs for all 5 colormaps in `spectrogram.wgsl`. The CPU
applies `NormalizationStrategy` and packs results as `R8Unorm` before GPU upload.
Waveform peak data is `Rg8Unorm` (R=peak_max, G=peak_min, both remapped from [-1,1] to [0,1]).
```

#### Public API Entry Points

```rust
// Load + decode + analyze (feature: audio-decode)
pub async fn load_audio(source: AudioSource, params: AnalysisParams)
    -> Result<(AudioBuffer, FftCache)>;

// Analysis only — caller supplies pre-decoded PCM
pub fn compute_cache(buffer: &AudioBuffer, params: AnalysisParams)
    -> Result<FftCache>;

// Accept a pre-computed cache from the caller
pub fn cache_from_frames(
    frames: Vec<FftFrame>,
    mel_frames: Option<Vec<MelFrame>>,
    params: AnalysisParams,
    sample_rate: u32,
) -> FftCache;

// Export (feature: export) — synchronous, CPU-only, no GPU required
pub fn thumbnail_bytes(cache: &FftCache, config: &RenderConfig, format: ImageFormat)
    -> Result<Vec<u8>>;
pub fn export_png(cache: &FftCache, config: &RenderConfig, writer: impl Write)
    -> Result<()>;
pub fn export_jpeg(cache: &FftCache, config: &RenderConfig, quality: u8, writer: impl Write)
    -> Result<()>;
```

---

## Module Layout

```
bigwave/
  Cargo.toml
  build.rs                   # naga WGSL validation in debug builds
  src/
    lib.rs                   # re-exports, feature gate checks
    error.rs                 # unified Error, AnalysisError, RenderError, DecodeError, ExportError

    analysis/
      mod.rs                 # AnalysisParams, NormalizationStrategy, WindowFunction
      fft.rs                 # realfft STFT loop; rayon-parallel on native, serial on WASM
      mel.rs                 # mel filterbank construction (HTK formula), Hz↔mel↔bin mapping
      cache.rs               # FftCache, FftFrame, MelFrame; content_hash; serde impls
      window.rs              # Hann / Hamming / Blackman / Rectangular window functions
      normalize.rs           # NormalizationStrategy enum: PerFrame, Global, LogDb, Custom

    decode/                  # feature: audio-decode
      mod.rs                 # AudioBuffer type (f32 samples + sample_rate + duration)
      symphonia.rs           # symphonia decoder; mono mix; async wrapper (cfg-dispatched)

    render/
      mod.rs                 # RenderTarget trait, RenderConfig, Viewport, VisualizationMode
      config.rs              # RenderConfig builder, ColorMap, WaveformConfig, SpectrogramConfig
      color.rs               # ColorMap enum; Viridis/Magma/Inferno/Plasma/Grayscale LUTs

      gpu/                   # feature: gpu
        mod.rs               # Renderer struct; prepare+draw orchestration
        waveform.rs          # WaveformPipeline + PreparedWaveform; Rg8Unorm peak texture
        spectrogram.rs       # SpectrogramPipeline + PreparedSpectrogram; R8Unorm data texture
        targets/
          mod.rs             # RenderTarget trait
          native.rs          # NativeSurfaceTarget wrapping wgpu::SurfaceTexture
          offscreen.rs       # OffscreenTarget: wgpu::Texture with COPY_SRC for readback
          wasm.rs            # WasmCanvasTarget: SurfaceTexture-backed target for canvas surfaces

      software/
        mod.rs               # SoftwareRenderer struct (zero GPU deps)
        waveform.rs          # CPU waveform rasterization → RGBA pixel buffer
        spectrogram.rs       # CPU spectrogram rasterization; bilinear interpolation

      export.rs              # feature: export — encode pixel buffer to PNG/JPEG via image crate

    shaders/
      waveform.wgsl          # full-screen quad; samples Rg8Unorm peak texture; draws peak envelope
      spectrogram.wgsl       # full-screen quad; samples R8Unorm data texture; inline colormap LUTs

    platform/
      mod.rs                 # cfg-dispatch between native and WASM paths
      wasm.rs                # #[wasm_bindgen] entry points: WasmRenderer (async GPU setup),
                             #   WasmAudioBuffer, WasmFftCache, loadAudioBytes()
```

**Shader bundling**: WGSL files embedded via `include_str!()` at compile time.
`build.rs` validates WGSL via `naga` in debug builds.

---

## Feature Flags

```toml
[features]
default      = ["audio-decode", "export"]
gpu          = ["dep:wgpu", "dep:bytemuck"]
export       = ["dep:image"]
audio-decode = ["dep:symphonia"]
serde        = ["dep:serde", "dep:bincode"]
wasm         = ["gpu", "wgpu/webgl",              # implies gpu; adds WebGL2 backend
                "dep:wasm-bindgen", "dep:web-sys", "dep:js-sys",
                "dep:wasm-bindgen-futures", "dep:console_error_panic_hook"]
wasm-threads = ["wasm", "dep:wasm-bindgen-rayon"]
wasm-webgpu  = ["wasm", "wgpu/webgpu"]            # opt-in WebGPU instead of WebGL2
```

**WASM note**: `getrandom` requires `features = ["wasm_js"]` on `wasm32-unknown-unknown` (declared
as a target-specific dependency). The native wgpu backends (Metal/DX12/Vulkan) are inert on
wasm32 — wgpu gates them with `#[cfg(not(target_arch = "wasm32"))]` internally.

The library without any features compiles and is useful: a caller can supply raw `f32` samples
and receive an `FftCache` (analysis only), handling rendering themselves.

---

## WASM / JS Public API

Exposed via `#[wasm_bindgen]` in `src/platform/wasm.rs` when built with `--features wasm`.

```typescript
// Decode audio bytes and compute FFT cache in one call.
// Returns [WasmAudioBuffer, WasmFftCache].
// mel_bands = 0 disables mel filterbank.
async function loadAudioBytes(
    data: Uint8Array,
    fftSize: number, hopSize: number, melBands: number,
): Promise<[WasmAudioBuffer, WasmFftCache]>;

class WasmAudioBuffer {
    static fromRaw(samples: Float32Array, sampleRate: number): WasmAudioBuffer;
    durationSecs(): number;
    sampleRate(): number;
    sampleCount(): number;
}

class WasmFftCache {
    static compute(
        audio: WasmAudioBuffer,
        fftSize: number, hopSize: number, melBands: number,
    ): WasmFftCache;
    durationSecs(): number;
    contentHash(): number;   // u64 truncated to f64
    frameCount(): number;
    hasMel(): boolean;
}

class WasmRenderer {
    // Async: requests adapter + device, configures WebGL2 (or WebGPU) surface.
    static new(canvas: HTMLCanvasElement): Promise<WasmRenderer>;

    // mode: "spectrogram" | "waveform" | "combined"
    // colormap: "viridis" | "magma" | "inferno" | "plasma" | "grayscale"
    render(cache: WasmFftCache, audio: WasmAudioBuffer, mode: string, colormap: string): void;

    // Call on canvas resize before the next render().
    resize(width: number, height: number): void;
}
```

`WasmRenderer` uses the existing GPU `Renderer` (`src/render/gpu/mod.rs`) with a
`wgpu::Surface` created from the canvas via `SurfaceTarget::Canvas`. WebGL2 is the default;
pass `wasm-webgpu` feature at build time to target the WebGPU backend instead.

---

## Resolved Design Decisions

| Decision | Choice | Rationale |
|---|---|---|
| `ColorMap` | Closed `enum` (Viridis/Magma/Inferno/Plasma/Grayscale) | No `dyn` overhead; custom palettes deferred to v0.2 |
| `AudioSource::RawSamples` | `f32` only | Callers convert before passing in; keeps boundary simple |
| `Viewport` units | Absolute `Range<f32>` seconds/Hz | Intuitive; `Viewport::full(cache)` provided as convenience |
| WASM main-thread jank | Caller's responsibility | `compute_cache` stays sync; callers use a Web Worker if needed |
| Normalization storage | Raw linear magnitudes in cache | Same cache reusable across different normalization configs |
| WASM canvas | Accept `HtmlCanvasElement` directly | No string/ID coupling; plain `cfg`-dispatch internally |
| Multi-channel | Default mono mix; `ChannelSelection` enum | Dual-FFT doubles cache size — not the default |
| Waveform source | Raw `AudioBuffer` samples, not FFT | Peak-envelope accuracy; FFT cache is for spectrogram only |
| Async dispatch | `#[cfg(target_arch = "wasm32")]` branches in `load_audio` | Simpler than a `AsyncFileReader` abstraction trait |
| WASM RNG | `getrandom` pinned with `features = ["wasm_js"]` as a target dep | Required for wasm32-unknown-unknown; wgpu depends on it transitively |
| `wasm` implies `gpu` | `wasm` feature activates `gpu` + `wgpu/webgl` | WASM target always renders via GPU (WebGL2); no CPU-only WASM path |

---

## Open Questions

1. **`cache_is_valid` helper**: Should the library expose
   `cache_is_valid(cache: &FftCache, buffer: &AudioBuffer, params: &AnalysisParams) -> bool`
   (recomputes hash for comparison), or leave staleness detection entirely to the caller?

---

## Critical Files (implementation order)

1. `src/analysis/cache.rs` — `FftCache` type stability; everything downstream depends on it
2. `src/render/mod.rs` — `RenderTarget` trait + `RenderConfig`; the analysis/rendering seam
3. `src/analysis/fft.rs` — STFT correctness; determines all visual output
4. `src/render/gpu/mod.rs` — `Renderer`; most complex single component
5. `src/shaders/spectrogram.wgsl` — colormap application; bugs only visible in rendered output

---

## Visualization Modes

| Mode | Source data | Variants |
|---|---|---|
| Waveform | Raw `AudioBuffer` samples (peak envelope) | Monochrome, gradient; top-only, mirrored |
| Mel spectrogram | `FftCache.mel_frames` | Color maps; log/linear frequency axis |
| Combined stack | Both | Waveform above spectrogram |

All modes share: `ColorMap`, `NormalizationStrategy`, `Viewport` (zoom), adjustable at render time.
