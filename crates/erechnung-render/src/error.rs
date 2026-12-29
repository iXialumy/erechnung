use std::path::PathBuf;

use erechnung_core::CoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error(transparent)]
    Core(#[from] CoreError),

    #[error("invalid layout preset: {field}: {reason}")]
    InvalidLayout { field: &'static str, reason: String },

    #[error("cannot read {kind} '{}': {source}", path.display())]
    Asset {
        kind: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("output mode '{0}' has no PDF representation")]
    NoPdfForMode(erechnung_core::domain::OutputMode),

    #[error("invalid raster scale {0}")]
    InvalidScale(f32),

    #[error("invoice layout failed: {0}")]
    Typst(String),

    #[error("PDF processing failed: {0}")]
    Pdf(String),
}

pub type Result<T> = std::result::Result<T, RenderError>;
