#[cfg(feature = "audio-decode")]
pub mod symphonia;

pub use crate::analysis::fft::AudioBuffer;

/// Input source for `load_audio`.
pub enum AudioSource {
    /// Path to a file on disk (native only).
    #[cfg(not(target_arch = "wasm32"))]
    File(std::path::PathBuf),
    /// Raw bytes (e.g. from a network fetch in WASM).
    Bytes(Vec<u8>),
    /// Pre-decoded f32 samples, normalised [-1, 1].
    RawSamples { samples: Vec<f32>, sample_rate: u32 },
}
