use thiserror::Error;

use crate::domain::validation::ValidationReport;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML configuration parse error: {0}")]
    TomlParse(#[from] toml::de::Error),

    #[error("JSON parse/serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("XML serialization error: {0}")]
    Xml(String),

    #[error("invalid decimal value '{value}': {reason}")]
    InvalidDecimal { value: String, reason: String },

    #[error("invalid date value '{value}': {reason}")]
    InvalidDate { value: String, reason: String },

    #[error("invalid enum/code value '{value}' for {kind}")]
    InvalidCode { kind: &'static str, value: String },

    #[error("UNC/network database path is not supported with SQLite WAL mode: {path}")]
    UncDatabasePath { path: String },

    #[error("cannot determine OS application directories")]
    MissingProjectDirs,

    #[error("entity not found: {entity} (id={id})")]
    NotFound { entity: &'static str, id: String },

    #[error("invalid invoice state transition: {0}")]
    InvalidState(String),

    #[error("batch job {batch_job_id} already ran for period '{period_key}' (use force to override)")]
    BatchPeriodAlreadyRun {
        batch_job_id: i64,
        period_key: String,
    },

    #[error("invoice validation failed with {} error(s): {}", .0.error_count(), .0.summary())]
    ValidationFailed(ValidationReport),

    #[error("legacy import error: {0}")]
    LegacyImport(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
