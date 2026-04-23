use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use std::sync::Arc;

use crate::analysis::{AnalysisParams, WindowFunction};
use crate::analysis::fft::{AudioBuffer, compute_cache};
use crate::analysis::cache::FftCache;
use crate::analysis::normalize::NormalizationStrategy;
use crate::render::{RenderConfig, Viewport, VisualizationMode, WaveformStyle};
use crate::render::color::ColorMap;
use crate::render::gpu::Renderer;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub struct WasmAudioBuffer(AudioBuffer);

#[wasm_bindgen]
impl WasmAudioBuffer {
    #[wasm_bindgen(js_name = fromRaw)]
    pub fn from_raw(samples: Vec<f32>, sample_rate: u32) -> WasmAudioBuffer {
        WasmAudioBuffer(AudioBuffer { samples, sample_rate })
    }

    #[wasm_bindgen(js_name = durationSecs)]
    pub fn duration_secs(&self) -> f64 {
        self.0.duration_secs()
    }

    #[wasm_bindgen(js_name = sampleRate)]
    pub fn sample_rate(&self) -> u32 {
        self.0.sample_rate
    }

    #[wasm_bindgen(js_name = sampleCount)]
    pub fn sample_count(&self) -> usize {
        self.0.samples.len()
    }
}

#[wasm_bindgen]
pub struct WasmFftCache(FftCache);

#[wasm_bindgen]
impl WasmFftCache {
    /// Compute an FFT cache from an audio buffer.
    ///
    /// `mel_bands = 0` disables mel filterbank computation.
    pub fn compute(
        audio: &WasmAudioBuffer,
        fft_size: usize,
        hop_size: usize,
        mel_bands: u32,
    ) -> Result<WasmFftCache, JsError> {
        let mel = if mel_bands > 0 { Some(mel_bands as usize) } else { None };
        let params = AnalysisParams {
            fft_size,
            hop_size,
            window: WindowFunction::Hann,
            mel_bands: mel,
            mel_freq_min: 20.0,
            mel_freq_max: None,
        };
        let cache = compute_cache(&audio.0, params)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(WasmFftCache(cache))
    }

    /// Recompute with full analysis parameter control. Does not re-decode audio.
    ///
    /// `mel_bands = 0` disables mel filterbank. `mel_freq_max = 0.0` uses Nyquist.
    /// `window`: `"hann"` | `"hamming"` | `"blackman"` | `"rectangular"`.
    #[wasm_bindgen(js_name = computeFull)]
    pub fn compute_full(
        audio: &WasmAudioBuffer,
        fft_size: usize,
        hop_size: usize,
        mel_bands: u32,
        window: &str,
        mel_freq_min: f32,
        mel_freq_max: f32,
    ) -> Result<WasmFftCache, JsError> {
        let params = parse_analysis_params(fft_size, hop_size, mel_bands, window, mel_freq_min, mel_freq_max);
        let cache = compute_cache(&audio.0, params)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(WasmFftCache(cache))
    }

    #[wasm_bindgen(js_name = durationSecs)]
    pub fn duration_secs(&self) -> f64 {
        self.0.duration_secs
    }

    /// Returns the content hash as f64 (JS has no u64).
    #[wasm_bindgen(js_name = contentHash)]
    pub fn content_hash(&self) -> f64 {
        self.0.content_hash as f64
    }

    #[wasm_bindgen(js_name = frameCount)]
    pub fn frame_count(&self) -> usize {
        self.0.frames.len()
    }

    #[wasm_bindgen(js_name = hasMel)]
    pub fn has_mel(&self) -> bool {
        self.0.mel_frames.is_some()
    }

    #[wasm_bindgen(js_name = nyquistHz)]
    pub fn nyquist_hz(&self) -> f32 {
        self.0.nyquist_hz()
    }

    #[wasm_bindgen(js_name = sampleRate)]
    pub fn sample_rate(&self) -> u32 {
        self.0.sample_rate
    }
}

#[wasm_bindgen]
pub struct WasmRenderer {
    renderer: Renderer,
    surface: wgpu::Surface<'static>,
    device: Arc<wgpu::Device>,
    #[allow(dead_code)]
    queue: Arc<wgpu::Queue>,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
}

#[wasm_bindgen]
impl WasmRenderer {
    /// Create a GPU renderer targeting the given canvas.
    ///
    /// Uses WebGL2 by default; WebGPU when built with the `wasm-webgpu` feature.
    /// Returns a Promise that resolves to a `WasmRenderer`.
    pub async fn new(canvas: HtmlCanvasElement) -> Result<WasmRenderer, JsError> {
        let width = canvas.width();
        let height = canvas.height();

        #[cfg(feature = "wasm-webgpu")]
        let backends = wgpu::Backends::BROWSER_WEBGPU;
        #[cfg(not(feature = "wasm-webgpu"))]
        let backends = wgpu::Backends::GL;

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });

        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| JsError::new(&e.to_string()))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| JsError::new("no suitable GPU adapter found"))?;

        #[cfg(feature = "wasm-webgpu")]
        let limits = wgpu::Limits::default();
        #[cfg(not(feature = "wasm-webgpu"))]
        let limits = wgpu::Limits::downlevel_webgl2_defaults();

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("bigwave"),
                    required_features: wgpu::Features::empty(),
                    required_limits: limits,
                },
                None,
            )
            .await
            .map_err(|e| JsError::new(&e.to_string()))?;

        let device = Arc::new(device);
        let queue = Arc::new(queue);

        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.first().copied()
            .unwrap_or(wgpu::TextureFormat::Rgba8UnormSrgb);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let renderer = Renderer::new(Arc::clone(&device), Arc::clone(&queue), format)
            .map_err(|e| JsError::new(&e.to_string()))?;

        Ok(WasmRenderer { renderer, surface, device, queue, format, width, height })
    }

    /// Render the visualization to the canvas.
    ///
    /// `mode`: `"spectrogram"` (default), `"waveform"`, or `"combined"`
    /// `colormap`: `"viridis"` (default), `"magma"`, `"inferno"`, `"plasma"`, `"grayscale"`
    pub fn render(
        &self,
        cache: &WasmFftCache,
        audio: &WasmAudioBuffer,
        mode: &str,
        colormap: &str,
    ) -> Result<(), JsError> {
        let viz_mode = match mode {
            "waveform" => VisualizationMode::Waveform(WaveformStyle::Mirrored),
            "combined" => VisualizationMode::Combined { waveform_fraction: 0.2 },
            _ => VisualizationMode::MelSpectrogram,
        };

        let color_map = match colormap {
            "magma" => ColorMap::Magma,
            "inferno" => ColorMap::Inferno,
            "plasma" => ColorMap::Plasma,
            "grayscale" => ColorMap::Grayscale,
            _ => ColorMap::Viridis,
        };

        let config = RenderConfig {
            width: self.width,
            height: self.height,
            mode: viz_mode,
            color_map,
            normalization: NormalizationStrategy::LogDb {
                ref_magnitude: 1.0,
                floor_db: -80.0,
            },
            background: [0, 0, 0, 255],
        };

        let viewport = Viewport::full(&cache.0);

        let surface_texture = self
            .surface
            .get_current_texture()
            .map_err(|e| JsError::new(&e.to_string()))?;

        self.renderer
            .render_to_surface(surface_texture, &cache.0, &audio.0, &config, &viewport)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Render with full parameter control including normalization, waveform style, and viewport.
    ///
    /// `mode`: `"spectrogram"` | `"waveform"` | `"combined"`
    /// `waveform_style`: `"monochrome"` | `"gradient"` | `"mirrored"`
    /// `colormap`: `"viridis"` | `"magma"` | `"inferno"` | `"plasma"` | `"grayscale"`
    /// `norm_strategy`: `"per_frame"` | `"global"` | `"log_db"`
    /// Viewport: pass `f32::NAN` for any range bound to use the full extent.
    #[wasm_bindgen(js_name = renderFull)]
    pub fn render_full(
        &self,
        cache: &WasmFftCache,
        audio: &WasmAudioBuffer,
        mode: &str,
        waveform_style: &str,
        waveform_fraction: f32,
        colormap: &str,
        norm_strategy: &str,
        norm_ref_magnitude: f32,
        norm_floor_db: f32,
        time_start: f32,
        time_end: f32,
        freq_start: f32,
        freq_end: f32,
    ) -> Result<(), JsError> {
        let wf_style = match waveform_style {
            "monochrome" => WaveformStyle::Monochrome,
            "gradient"   => WaveformStyle::Gradient,
            _            => WaveformStyle::Mirrored,
        };

        let viz_mode = match mode {
            "waveform" => VisualizationMode::Waveform(wf_style),
            "combined" => VisualizationMode::Combined { waveform_fraction },
            _          => VisualizationMode::MelSpectrogram,
        };

        let color_map = match colormap {
            "magma"     => ColorMap::Magma,
            "inferno"   => ColorMap::Inferno,
            "plasma"    => ColorMap::Plasma,
            "grayscale" => ColorMap::Grayscale,
            _           => ColorMap::Viridis,
        };

        let normalization = match norm_strategy {
            "per_frame" => NormalizationStrategy::PerFrame,
            "global"    => NormalizationStrategy::Global,
            _           => NormalizationStrategy::LogDb {
                ref_magnitude: norm_ref_magnitude,
                floor_db: norm_floor_db,
            },
        };

        let config = RenderConfig {
            width: self.width,
            height: self.height,
            mode: viz_mode,
            color_map,
            normalization,
            background: [0, 0, 0, 255],
        };

        let full = Viewport::full(&cache.0);
        let viewport = Viewport {
            time_range: if time_start.is_nan() || time_end.is_nan() {
                full.time_range.clone()
            } else {
                time_start..time_end
            },
            freq_range: if freq_start.is_nan() || freq_end.is_nan() {
                full.freq_range.clone()
            } else {
                freq_start..freq_end
            },
        };

        let surface_texture = self
            .surface
            .get_current_texture()
            .map_err(|e| JsError::new(&e.to_string()))?;

        self.renderer
            .render_to_surface(surface_texture, &cache.0, &audio.0, &config, &viewport)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Update the renderer when the canvas is resized.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        self.surface.configure(&self.device, &config);
    }
}

fn parse_analysis_params(
    fft_size: usize,
    hop_size: usize,
    mel_bands: u32,
    window: &str,
    mel_freq_min: f32,
    mel_freq_max: f32,
) -> AnalysisParams {
    let window_fn = match window {
        "hamming"     => WindowFunction::Hamming,
        "blackman"    => WindowFunction::Blackman,
        "rectangular" => WindowFunction::Rectangular,
        _             => WindowFunction::Hann,
    };
    AnalysisParams {
        fft_size,
        hop_size,
        window: window_fn,
        mel_bands: if mel_bands > 0 { Some(mel_bands as usize) } else { None },
        mel_freq_min,
        mel_freq_max: if mel_freq_max > 0.0 { Some(mel_freq_max) } else { None },
    }
}

/// Decode audio bytes and compute an FFT cache in one step.
///
/// `mel_bands = 0` disables mel filterbank computation.
/// Returns a two-element JS array: `[WasmAudioBuffer, WasmFftCache]`.
#[cfg(feature = "audio-decode")]
#[wasm_bindgen(js_name = loadAudioBytes)]
pub async fn load_audio_bytes(
    data: Vec<u8>,
    fft_size: usize,
    hop_size: usize,
    mel_bands: u32,
) -> Result<js_sys::Array, JsError> {
    let audio_buffer = crate::decode::symphonia::decode_bytes(data)
        .map_err(|e| JsError::new(&e.to_string()))?;

    let mel = if mel_bands > 0 { Some(mel_bands as usize) } else { None };
    let params = AnalysisParams {
        fft_size,
        hop_size,
        window: WindowFunction::Hann,
        mel_bands: mel,
        mel_freq_min: 20.0,
        mel_freq_max: None,
    };

    let cache = compute_cache(&audio_buffer, params)
        .map_err(|e| JsError::new(&e.to_string()))?;

    let result = js_sys::Array::new();
    result.push(&JsValue::from(WasmAudioBuffer(audio_buffer)));
    result.push(&JsValue::from(WasmFftCache(cache)));
    Ok(result)
}

/// Decode audio bytes and compute an FFT cache with full parameter control.
///
/// `mel_bands = 0` disables mel filterbank. `mel_freq_max = 0.0` uses Nyquist.
/// `window`: `"hann"` | `"hamming"` | `"blackman"` | `"rectangular"`.
/// Returns a two-element JS array: `[WasmAudioBuffer, WasmFftCache]`.
#[cfg(feature = "audio-decode")]
#[wasm_bindgen(js_name = loadAudioBytesFull)]
pub async fn load_audio_bytes_full(
    data: Vec<u8>,
    fft_size: usize,
    hop_size: usize,
    mel_bands: u32,
    window: &str,
    mel_freq_min: f32,
    mel_freq_max: f32,
) -> Result<js_sys::Array, JsError> {
    let audio_buffer = crate::decode::symphonia::decode_bytes(data)
        .map_err(|e| JsError::new(&e.to_string()))?;

    let params = parse_analysis_params(fft_size, hop_size, mel_bands, window, mel_freq_min, mel_freq_max);
    let cache = compute_cache(&audio_buffer, params)
        .map_err(|e| JsError::new(&e.to_string()))?;

    let result = js_sys::Array::new();
    result.push(&JsValue::from(WasmAudioBuffer(audio_buffer)));
    result.push(&JsValue::from(WasmFftCache(cache)));
    Ok(result)
}
