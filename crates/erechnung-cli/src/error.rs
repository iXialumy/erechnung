use erechnung_core::CoreError;
use erechnung_render::RenderError;
use thiserror::Error;

/// Process exit codes per Issue #20.
pub const EXIT_SUCCESS: u8 = 0;
pub const EXIT_RUNTIME_ERROR: u8 = 1;
pub const EXIT_VALIDATION_ERROR: u8 = 2;
pub const EXIT_PARTIAL_BATCH_FAILURE: u8 = 3;

#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Runtime(String),

    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    PartialBatch(String),
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Runtime(_) => EXIT_RUNTIME_ERROR,
            Self::Validation(_) => EXIT_VALIDATION_ERROR,
            Self::PartialBatch(_) => EXIT_PARTIAL_BATCH_FAILURE,
        }
    }
}

impl From<CoreError> for CliError {
    fn from(err: CoreError) -> Self {
        match &err {
            CoreError::ValidationFailed(_)
            | CoreError::InvalidDecimal { .. }
            | CoreError::InvalidDate { .. }
            | CoreError::InvalidCode { .. }
            | CoreError::UncDatabasePath { .. }
            | CoreError::NotFound { .. }
            | CoreError::InvalidState(_)
            | CoreError::BatchPeriodAlreadyRun { .. }
            | CoreError::LegacyImport(_) => Self::Validation(err.to_string()),
            CoreError::Database(_)
            | CoreError::Migration(_)
            | CoreError::Io(_)
            | CoreError::TomlParse(_)
            | CoreError::Json(_)
            | CoreError::Xml(_)
            | CoreError::MissingProjectDirs => Self::Runtime(err.to_string()),
        }
    }
}

impl From<RenderError> for CliError {
    fn from(err: RenderError) -> Self {
        match err {
            RenderError::Core(core) => Self::from(core),
            RenderError::InvalidLayout { .. }
            | RenderError::NoPdfForMode(_)
            | RenderError::InvalidScale(_) => Self::Validation(err.to_string()),
            RenderError::Asset { .. } | RenderError::Typst(_) | RenderError::Pdf(_) => {
                Self::Runtime(err.to_string())
            }
        }
    }
}

impl From<std::io::Error> for CliError {
    fn from(err: std::io::Error) -> Self {
        Self::Runtime(format!("I/O error: {err}"))
    }
}

impl From<serde_json::Error> for CliError {
    fn from(err: serde_json::Error) -> Self {
        Self::Validation(format!("JSON error: {err}"))
    }
}

pub type CliResult<T> = Result<T, CliError>;
