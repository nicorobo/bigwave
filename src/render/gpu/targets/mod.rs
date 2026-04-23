pub mod native;
pub mod offscreen;

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
pub mod wasm;

pub use native::NativeSurfaceTarget;
pub use offscreen::OffscreenTarget;

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
pub use wasm::WasmCanvasTarget;

pub trait RenderTarget {
    fn texture_view(&self) -> &wgpu::TextureView;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn present(self);
}
