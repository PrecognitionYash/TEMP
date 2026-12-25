//! Timestamp-based output path resolver with collision guard (`_1`, `_2`, ...).

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;

use crate::core::models::RecorderError;

pub fn resolve_output_path(output_dir: &str) -> Result<PathBuf, RecorderError> {
    let dir = Path::new(output_dir);
    fs::create_dir_all(dir).map_err(|e| RecorderError::Io(e.to_string()))?;
    let stem = Local::now().format("%Y%m%d_%H%M%S").to_string();
    Ok(ensure_unique_path(dir, &stem))
}

fn ensure_unique_path(dir: &Path, stem: &str) -> PathBuf {
    let candidate = dir.join(format!("{stem}.wav"));
    if !candidate.exists() {
        return candidate;
    }
    for n in 1u32.. {
        let alt = dir.join(format!("{stem}_{n}.wav"));
        if !alt.exists() {
            return alt;
        }
    }
    unreachable!("u32 suffix space exhausted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avoids_overwriting_existing_wav() {
        let dir = std::env::temp_dir().join(format!("raw_rec_naming_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("20261225_120000.wav"), b"x").unwrap();
        assert_eq!(ensure_unique_path(&dir, "20261225_120000"), dir.join("20261225_120000_1.wav"));
        let _ = fs::remove_dir_all(&dir);
    }
}
