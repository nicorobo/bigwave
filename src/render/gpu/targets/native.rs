use super::RenderTarget;

pub struct NativeSurfaceTarget {
    surface_texture: wgpu::SurfaceTexture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl NativeSurfaceTarget {
    pub fn new(surface_texture: wgpu::SurfaceTexture) -> Self {
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let width = surface_texture.texture.width();
        let height = surface_texture.texture.height();
        Self { surface_texture, view, width, height }
    }
}

impl RenderTarget for NativeSurfaceTarget {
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
