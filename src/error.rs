use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("analysis error: {0}")]
    Analysis(#[from] AnalysisError),
    #[error("render error: {0}")]
    Render(#[from] RenderError),
    #[cfg(feature = "audio-decode")]
    #[error("decode error: {0}")]
    Decode(#[from] DecodeError),
    #[cfg(feature = "export")]
    #[error("export error: {0}")]
    Export(#[from] ExportError),
}

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error("fft size must be a power of two, got {0}")]
    InvalidFftSize(usize),
    #[error("hop size must be less than fft size")]
    InvalidHopSize,
    #[error("mel bands must be at least 1")]
    InvalidMelBands,
    #[error("audio buffer is empty")]
    EmptyBuffer,
    #[error("fft error: {0}")]
    Fft(String),
}

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("viewport time range is empty or invalid")]
    InvalidViewport,
    #[error("render dimensions must be non-zero")]
    InvalidDimensions,
}

#[cfg(feature = "audio-decode")]
#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("unsupported format")]
    UnsupportedFormat,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("decode failed: {0}")]
    Symphonia(String),
}

#[cfg(feature = "export")]
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("image encoding failed: {0}")]
    Encode(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
