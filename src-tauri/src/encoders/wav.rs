//! Buffered canonical 44-byte WAV encoder (`WavF32` / `WavI24`) with 64 KiB write batching.
//! Writes standard PCM (`1`) / IEEE Float (`3`) headers instead of `WAVE_FORMAT_EXTENSIBLE`
//! so mono recordings have no `Left` channel mask and play centered in both ears on macOS.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::core::models::{AudioFormat, RecorderError};
use crate::core::traits::AudioEncoder;

const WRITE_BUFFER_BYTES: usize = 64 * 1024;
const I24_MAX: f32 = 8_388_607.0;

pub struct WavEncoder {
    writer: BufWriter<File>,
    format: AudioFormat,
    data_bytes: u64,
}

impl WavEncoder {
    pub fn create(
        path: &Path,
        format: AudioFormat,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, RecorderError> {
        let file = File::create(path).map_err(|e| RecorderError::Io(e.to_string()))?;
        let mut writer = BufWriter::with_capacity(WRITE_BUFFER_BYTES, file);
        let (audio_format, bits_per_sample): (u16, u16) = match format {
            AudioFormat::WavF32 => (3, 32),
            AudioFormat::WavI24 => (1, 24),
        };
        let header = build_wav_header(audio_format, channels, sample_rate, bits_per_sample, 0);
        writer
            .write_all(&header)
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        Ok(Self {
            writer,
            format,
            data_bytes: 0,
        })
    }
}

impl AudioEncoder for WavEncoder {
    fn write_samples(&mut self, samples: &[f32]) -> Result<(), RecorderError> {
        match self.format {
            AudioFormat::WavF32 => {
                for &s in samples {
                    self.writer
                        .write_all(&s.to_le_bytes())
                        .map_err(|e| RecorderError::Io(e.to_string()))?;
                }
                self.data_bytes += (samples.len() * 4) as u64;
            }
            AudioFormat::WavI24 => {
                for &s in samples {
                    let pcm24 = (s.clamp(-1.0, 1.0) * I24_MAX).round() as i32;
                    let bytes = pcm24.to_le_bytes();
                    self.writer
                        .write_all(&bytes[..3])
                        .map_err(|e| RecorderError::Io(e.to_string()))?;
                }
                self.data_bytes += (samples.len() * 3) as u64;
            }
        }
        Ok(())
    }

    fn finalize(mut self: Box<Self>) -> Result<(), RecorderError> {
        let data_len = u32::try_from(self.data_bytes)
            .map_err(|_| RecorderError::Encoder("WAV file exceeded 4 GiB RIFF limit".into()))?;
        let riff_len = 36u32
            .checked_add(data_len)
            .ok_or_else(|| RecorderError::Encoder("WAV file exceeded 4 GiB RIFF limit".into()))?;

        self.writer
            .flush()
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        self.writer
            .seek(SeekFrom::Start(4))
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        self.writer
            .write_all(&riff_len.to_le_bytes())
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        self.writer
            .seek(SeekFrom::Start(40))
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        self.writer
            .write_all(&data_len.to_le_bytes())
            .map_err(|e| RecorderError::Io(e.to_string()))?;
        self.writer
            .flush()
            .map_err(|e| RecorderError::Io(e.to_string()))
    }
}

fn build_wav_header(
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data_len: u32,
) -> [u8; 44] {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * block_align as u32;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&36u32.saturating_add(data_len).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&audio_format.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_len.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn writes_canonical_centered_mono_wav_header() {
        let path = std::env::temp_dir().join(format!("raw_rec_wav_{}.wav", std::process::id()));
        let mut enc = Box::new(WavEncoder::create(&path, AudioFormat::WavI24, 44_100, 1).unwrap());
        enc.write_samples(&[0.0, 0.5, -0.5]).unwrap();
        enc.finalize().unwrap();
        let bytes = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(bytes.len(), 44 + 9);
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1); // WAVE_FORMAT_PCM (no 0xFFFE mask)
        assert_eq!(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]), 45);
        assert_eq!(u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]), 9);
    }
}
