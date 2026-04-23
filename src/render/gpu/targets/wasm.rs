use super::RenderTarget;

pub struct WasmCanvasTarget {
    surface_texture: wgpu::SurfaceTexture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl WasmCanvasTarget {
    pub fn new(surface_texture: wgpu::SurfaceTexture, width: u32, height: u32) -> Self {
        let view = surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { surface_texture, view, width, height }
    }
}

impl RenderTarget for WasmCanvasTarget {
    fn texture_view(&self) -> &wgpu::TextureView {
        &self.view
    }
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn present(self) {
        self.surface_texture.present();
    }
}
