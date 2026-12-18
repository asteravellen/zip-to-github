//! OCR Engine abstraction and local Tesseract CLI adapter (Module 63).
use pouchly_error::{PouchlyError, PouchlyResult};
use std::path::Path;
use std::process::Command;

pub trait OcrEngine: Send + Sync {
    fn extract_text(&self, image_path: &Path) -> PouchlyResult<String>;
}

/// Real local Tesseract OCR adapter. Fails explicitly if `tesseract` binary is not installed.
#[derive(Debug, Clone)]
pub struct TesseractCliOcr {
    pub binary: String,
    pub language: String,
}

impl Default for TesseractCliOcr {
    fn default() -> Self {
        Self {
            binary: "tesseract".to_string(),
            language: "eng".to_string(),
        }
    }
}

impl OcrEngine for TesseractCliOcr {
    fn extract_text(&self, image_path: &Path) -> PouchlyResult<String> {
        if !image_path.is_file() {
            return Err(PouchlyError::not_found("image", &image_path.display().to_string()));
        }
        let output = Command::new(&self.binary)
            .arg(image_path)
            .arg("stdout")
            .arg("-l")
            .arg(&self.language)
            .output()
            .map_err(|e| PouchlyError::internal(format!("tesseract invocation failed: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(PouchlyError::internal(format!("tesseract error: {stderr}")));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}
