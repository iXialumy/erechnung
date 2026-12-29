use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};

pub const ENV_DB_PATH: &str = "ERECHNUNG_DB";
pub const ENV_CONFIG_PATH: &str = "ERECHNUNG_CONFIG";
pub const ENV_OUTPUT_DIR: &str = "ERECHNUNG_OUTPUT_DIR";
pub const ENV_LOG_LEVEL: &str = "ERECHNUNG_LOG_LEVEL";

/// Optional minimal host-level bootstrap overrides stored in `config.toml`.
/// Domain and application state live exclusively in SQLite (`erechnung.db`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapConfig {
    pub database_path: Option<PathBuf>,
    pub default_output_dir: Option<PathBuf>,
    pub log_level: Option<String>,
}

/// Explicit CLI-flag overrides (highest precedence).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BootstrapOverrides {
    pub database_path: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
    pub default_output_dir: Option<PathBuf>,
    pub log_level: Option<String>,
}

/// Environment variable overrides (second precedence, below CLI flags).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvOverrides {
    pub database_path: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
    pub default_output_dir: Option<PathBuf>,
    pub log_level: Option<String>,
}

impl EnvOverrides {
    pub fn from_process_env() -> Self {
        Self {
            database_path: std::env::var_os(ENV_DB_PATH)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            config_path: std::env::var_os(ENV_CONFIG_PATH)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            default_output_dir: std::env::var_os(ENV_OUTPUT_DIR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            log_level: std::env::var(ENV_LOG_LEVEL)
                .ok()
                .filter(|v| !v.trim().is_empty()),
        }
    }
}

/// Resolved OS-standard paths and bootstrap parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub database_path: PathBuf,
    pub config_path: PathBuf,
    pub default_output_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_level: String,
}

/// Detect Windows UNC / SMB network paths (`\\server\share`, `//server/share`, `\\?\UNC\...`)
/// where SQLite WAL shared-memory (`-shm`) is unsupported and risks corruption.
pub fn is_unc_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let trimmed = s.trim();
    if trimmed.starts_with(r"\\?\UNC\") || trimmed.starts_with(r"\\?\unc\") {
        return true;
    }
    if trimmed.starts_with(r"\\") && !trimmed.starts_with(r"\\?\") {
        return true;
    }
    if trimmed.starts_with("//") {
        return true;
    }
    false
}

/// Resolve application paths with strict precedence:
/// `CLI flags > env vars > config.toml > ProjectDirs defaults`.
/// Rejects UNC network `database_path` values.
pub fn resolve_paths(
    cli: &BootstrapOverrides,
    env: &EnvOverrides,
) -> CoreResult<AppPaths> {
    let project_dirs =
        ProjectDirs::from("", "erechnung", "erechnung").ok_or(CoreError::MissingProjectDirs)?;

    let default_config_path = project_dirs.config_dir().join("config.toml");
    let config_path = cli
        .config_path
        .clone()
        .or_else(|| env.config_path.clone())
        .unwrap_or(default_config_path);

    let file_cfg = if config_path.exists() {
        let raw = std::fs::read_to_string(&config_path)?;
        toml::from_str::<BootstrapConfig>(&raw)?
    } else {
        BootstrapConfig::default()
    };

    let default_db_path = project_dirs.data_local_dir().join("erechnung.db");
    let database_path = cli
        .database_path
        .clone()
        .or_else(|| env.database_path.clone())
        .or(file_cfg.database_path)
        .unwrap_or(default_db_path);

    if is_unc_path(&database_path) {
        return Err(CoreError::UncDatabasePath {
            path: database_path.display().to_string(),
        });
    }

    let default_output_dir = cli
        .default_output_dir
        .clone()
        .or_else(|| env.default_output_dir.clone())
        .or(file_cfg.default_output_dir)
        .unwrap_or_else(|| project_dirs.data_local_dir().join("invoices"));

    let log_level = cli
        .log_level
        .clone()
        .or_else(|| env.log_level.clone())
        .or(file_cfg.log_level)
        .unwrap_or_else(|| "info".to_string());

    Ok(AppPaths {
        database_path,
        config_path,
        default_output_dir,
        cache_dir: project_dirs.cache_dir().to_path_buf(),
        log_level,
    })
}
