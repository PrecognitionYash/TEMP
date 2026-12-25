pub mod wav;

use std::path::Path;

use crate::core::models::{AudioFormat, RecorderError};
use crate::core::traits::AudioEncoder;

/// Format -> streaming encoder registry.
pub fn create_encoder(
    path: &Path,
    format: AudioFormat,
    sample_rate: u32,
    channels: u16,
) -> Result<Box<dyn AudioEncoder>, RecorderError> {
    match format {
        AudioFormat::WavF32 | AudioFormat::WavI24 => {
            Ok(Box::new(wav::WavEncoder::create(path, format, sample_rate, channels)?))
        }
    }
}
