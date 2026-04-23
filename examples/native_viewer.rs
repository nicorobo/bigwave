use std::sync::Arc;
use winit::{
    event::{ElementState, Event, WindowEvent},
    event_loop::EventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowBuilder},
};
use bigwave::{
    AnalysisParams, AudioBuffer, ColorMap, RenderConfig, Viewport,
    VisualizationMode,
    analysis::NormalizationStrategy,
    render::gpu::Renderer,
};

fn sine_wave(freq_hz: f32, sample_rate: u32, duration_secs: f32) -> AudioBuffer {
    let n = (sample_rate as f32 * duration_secs) as usize;
    let samples: Vec<f32> = (0..n)
        .map(|i| {
            (2.0 * std::f32::consts::PI * freq_hz * i as f32 / sample_rate as f32).sin()
        })
        .collect();
    AudioBuffer { samples, sample_rate }
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: Arc<wgpu::Device>,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");

    let audio = sine_wave(440.0, 44100, 3.0);
    let params = AnalysisParams {
        fft_size: 2048,
        hop_size: 512,
        window: bigwave::WindowFunction::Hann,
        mel_bands: Some(128),
        mel_freq_min: 20.0,
        mel_freq_max: None,
    };
    let cache = bigwave::compute_cache(&audio, params).expect("cache");
    let mut viewport = Viewport::full(&cache);
    let total_duration = cache.duration_secs as f32;

    let mut config = RenderConfig {
        width: 1024,
        height: 256,
        mode: VisualizationMode::Combined { waveform_fraction: 0.25 },
        color_map: ColorMap::Viridis,
        normalization: NormalizationStrategy::LogDb {
            ref_magnitude: 1.0,
            floor_db: -80.0,
        },
        background: [15, 15, 20, 255],
    };

    let mut gpu: Option<GpuState> = None;

    event_loop
        .run(move |event, elwt| {
            match event {
                Event::Resumed => {
                    if gpu.is_some() {
                        return;
                    }

                    let window = Arc::new(
                        WindowBuilder::new()
                            .with_title("bigwave — native viewer")
                            .with_inner_size(winit::dpi::LogicalSize::new(1024u32, 256u32))
                            .build(elwt)
                            .expect("window"),
                    );

                    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                        backends: wgpu::Backends::all(),
                        ..Default::default()
                    });

                    let surface = instance
                        .create_surface(Arc::clone(&window))
                        .expect("surface");

                    let (adapter, device, queue) = pollster::block_on(async {
                        let adapter = instance
                            .request_adapter(&wgpu::RequestAdapterOptions {
                                power_preference: wgpu::PowerPreference::default(),
                                compatible_surface: Some(&surface),
                                force_fallback_adapter: false,
                            })
                            .await
                            .expect("adapter");

                        let (device, queue) = adapter
                            .request_device(
                                &wgpu::DeviceDescriptor {
                                    label: None,
                                    required_features: wgpu::Features::empty(),
                                    required_limits: wgpu::Limits::default(),
                                },
                                None,
                            )
                            .await
                            .expect("device");

                        (adapter, device, queue)
                    });

                    let device = Arc::new(device);
                    let queue = Arc::new(queue);

                    let caps = surface.get_capabilities(&adapter);
                    let surface_format = caps.formats[0];

                    let sz = window.inner_size();
                    let surface_config = wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format: surface_format,
                        width: sz.width,
                        height: sz.height,
                        present_mode: wgpu::PresentMode::Fifo,
                        alpha_mode: caps.alpha_modes[0],
                        view_formats: vec![],
                        desired_maximum_frame_latency: 2,
                    };
                    surface.configure(&device, &surface_config);

                    let renderer =
                        Renderer::new(Arc::clone(&device), Arc::clone(&queue), surface_format)
                            .expect("renderer");

                    config.width = sz.width;
                    config.height = sz.height;

                    gpu = Some(GpuState { window, surface, device, surface_config, renderer });
                }
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                    elwt.exit();
                }
                Event::WindowEvent {
                    event: WindowEvent::Resized(new_size),
                    ..
                } => {
                    if let Some(ref mut g) = gpu {
                        if new_size.width > 0 && new_size.height > 0 {
                            g.surface_config.width = new_size.width;
                            g.surface_config.height = new_size.height;
                            g.surface.configure(&g.device, &g.surface_config);
                            config.width = new_size.width;
                            config.height = new_size.height;
                        }
                    }
                }
                Event::WindowEvent {
                    event: WindowEvent::RedrawRequested,
                    ..
                } => {
                    let Some(ref g) = gpu else { return };
                    let surface_texture = match g.surface.get_current_texture() {
                        Ok(t) => t,
                        Err(wgpu::SurfaceError::Lost) => {
                            g.surface.configure(&g.device, &g.surface_config);
                            return;
                        }
                        Err(_) => return,
                    };
                    g.renderer
                        .render_to_surface(surface_texture, &cache, &audio, &config, &viewport)
                        .expect("render");
                }
                Event::WindowEvent {
                    event: WindowEvent::KeyboardInput { event, .. },
                    ..
                } => {
                    if event.state == ElementState::Pressed && !event.repeat {
                        let span = viewport.time_range.end - viewport.time_range.start;
                        let step = span * 0.1;
                        match event.physical_key {
                            // Pan left / right
                            PhysicalKey::Code(KeyCode::ArrowLeft) => {
                                let new_start = (viewport.time_range.start - step).max(0.0);
                                viewport.time_range = new_start..(new_start + span).min(total_duration);
                            }
                            PhysicalKey::Code(KeyCode::ArrowRight) => {
                                let new_end = (viewport.time_range.end + step).min(total_duration);
                                viewport.time_range = (new_end - span).max(0.0)..new_end;
                            }
                            // Zoom in / out on time axis (= / -)
                            PhysicalKey::Code(KeyCode::Equal) | PhysicalKey::Code(KeyCode::NumpadAdd) => {
                                let mid = (viewport.time_range.start + viewport.time_range.end) / 2.0;
                                let new_span = (span * 0.8).max(0.05);
                                let new_start = (mid - new_span / 2.0).max(0.0);
                                viewport.time_range = new_start..(new_start + new_span).min(total_duration);
                            }
                            PhysicalKey::Code(KeyCode::Minus) | PhysicalKey::Code(KeyCode::NumpadSubtract) => {
                                let mid = (viewport.time_range.start + viewport.time_range.end) / 2.0;
                                let new_span = (span * 1.25).min(total_duration);
                                let new_start = (mid - new_span / 2.0).max(0.0);
                                viewport.time_range = new_start..(new_start + new_span).min(total_duration);
                            }
                            _ => {}
                        }
                        if let Some(ref g) = gpu {
                            g.window.request_redraw();
                        }
                    }
                }
                Event::AboutToWait => {
                    if let Some(ref g) = gpu {
                        g.window.request_redraw();
                    }
                }
                _ => {}
            }
        })
        .expect("event loop run");
}
