pub mod native;
pub mod offscreen;

pub use native::NativeSurfaceTarget;
pub use offscreen::OffscreenTarget;

pub trait RenderTarget {
    fn texture_view(&self) -> &wgpu::TextureView;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn present(self);
}
