use std::io::Write;

use image::{ImageEncoder, RgbaImage};
use image::codecs::{jpeg::JpegEncoder, png::PngEncoder};

use crate::error::ExportError;

pub fn encode_png(pixels: Vec<u8>, width: u32, height: u32, writer: impl Write) -> Result<(), ExportError> {
    let img = RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| ExportError::Encode("buffer size mismatch".into()))?;
    let mut buf = std::io::BufWriter::new(writer);
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), width, height, image::ColorType::Rgba8.into())
        .map_err(|e| ExportError::Encode(e.to_string()))
}

pub fn encode_jpeg(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    quality: u8,
    writer: impl Write,
) -> Result<(), ExportError> {
    // JPEG doesn't support alpha; strip to RGB
    let rgb: Vec<u8> = pixels
        .chunks_exact(4)
        .flat_map(|px| [px[0], px[1], px[2]])
        .collect();
    let mut buf = std::io::BufWriter::new(writer);
    JpegEncoder::new_with_quality(&mut buf, quality)
        .encode(&rgb, width, height, image::ColorType::Rgb8.into())
        .map_err(|e| ExportError::Encode(e.to_string()))
}
