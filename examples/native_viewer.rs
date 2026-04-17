use std::sync::Arc;
use winit::{
    event::{Event, WindowEvent},
    event_loop::EventLoop,
    window::WindowBuilder,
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

fn main() {
    pollster::block_on(run());
}

async fn run() {
    let event_loop = EventLoop::new().expect("event loop");
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("bigwave — native viewer")
            .with_inner_size(winit::dpi::LogicalSize::new(1024u32, 256u32))
            .build(&event_loop)
            .expect("window"),
    );

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..Default::default()
    });
    let surface = instance.create_surface(Arc::clone(&window)).expect("surface");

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

    let device = Arc::new(device);
    let queue = Arc::new(queue);

    let caps = surface.get_capabilities(&adapter);
    let surface_format = caps.formats[0];

    let size = window.inner_size();
    let mut surface_config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: size.width,
        height: size.height,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);

    // Test audio: 440 Hz sine, 3 seconds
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
    let viewport = Viewport::full(&cache);

    let mut config = RenderConfig {
        width: size.width,
        height: size.height,
        mode: VisualizationMode::Combined { waveform_fraction: 0.25 },
        color_map: ColorMap::Viridis,
        normalization: NormalizationStrategy::LogDb {
            ref_magnitude: 1.0,
            floor_db: -80.0,
        },
        background: [15, 15, 20, 255],
    };

    let renderer =
        Renderer::new(Arc::clone(&device), Arc::clone(&queue), surface_format)
            .expect("renderer");

    event_loop
        .run(move |event, elwt| {
            match event {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                    elwt.exit();
                }
                Event::WindowEvent {
                    event: WindowEvent::Resized(new_size),
                    ..
                } => {
                    if new_size.width > 0 && new_size.height > 0 {
                        surface_config.width = new_size.width;
                        surface_config.height = new_size.height;
                        surface.configure(&device, &surface_config);
                        config.width = new_size.width;
                        config.height = new_size.height;
                    }
                }
                Event::WindowEvent {
                    event: WindowEvent::RedrawRequested,
                    ..
                } => {
                    let surface_texture = match surface.get_current_texture() {
                        Ok(t) => t,
                        Err(wgpu::SurfaceError::Lost) => {
                            surface.configure(&device, &surface_config);
                            return;
                        }
                        Err(_) => return,
                    };
                    renderer
                        .render_to_surface(
                            surface_texture,
                            &cache,
                            &audio,
                            &config,
                            &viewport,
                        )
                        .expect("render");
                }
                Event::AboutToWait => {
                    window.request_redraw();
                }
                _ => {}
            }
        })
        .expect("event loop run");
}
