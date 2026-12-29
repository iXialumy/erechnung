use serde::{Deserialize, Serialize};
use std::ffi::OsString;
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

/// OS-standard per-user directories for this application.
#[derive(Debug, PartialEq, Eq)]
struct ProjectDirs {
    config: PathBuf,
    data_local: PathBuf,
    cache: PathBuf,
}

impl ProjectDirs {
    fn from_process_env() -> Option<Self> {
        Self::resolve(std::env::consts::OS, std::env::home_dir(), |name| {
            std::env::var_os(name)
        })
    }

    /// Relative values are ignored, as the XDG Base Directory specification requires.
    fn resolve(
        os: &str,
        home: Option<PathBuf>,
        var: impl Fn(&str) -> Option<OsString>,
    ) -> Option<Self> {
        let home = home.filter(|path| path.is_absolute());
        let base = |name: &str, fallback: &str| {
            var(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| home.as_ref().map(|home| home.join(fallback)))
        };
        match os {
            "windows" => {
                let app = Path::new("erechnung").join("erechnung");
                let local = base("LOCALAPPDATA", "AppData/Local")?.join(&app);
                Some(Self {
                    config: base("APPDATA", "AppData/Roaming")?.join(&app).join("config"),
                    data_local: local.join("data"),
                    cache: local.join("cache"),
                })
            }
            "macos" => {
                let library = home?.join("Library");
                let support = library.join("Application Support").join("erechnung.erechnung");
                Some(Self {
                    config: support.clone(),
                    data_local: support,
                    cache: library.join("Caches").join("erechnung.erechnung"),
                })
            }
            _ => Some(Self {
                config: base("XDG_CONFIG_HOME", ".config")?.join("erechnung"),
                data_local: base("XDG_DATA_HOME", ".local/share")?.join("erechnung"),
                cache: base("XDG_CACHE_HOME", ".cache")?.join("erechnung"),
            }),
        }
    }
}

/// Resolve application paths with strict precedence:
/// `CLI flags > env vars > config.toml > ProjectDirs defaults`.
/// Rejects UNC network `database_path` values.
pub fn resolve_paths(
    cli: &BootstrapOverrides,
    env: &EnvOverrides,
) -> CoreResult<AppPaths> {
    let project_dirs = ProjectDirs::from_process_env().ok_or(CoreError::MissingProjectDirs)?;

    let default_config_path = project_dirs.config.join("config.toml");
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

    let default_db_path = project_dirs.data_local.join("erechnung.db");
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
        .unwrap_or_else(|| project_dirs.data_local.join("invoices"));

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
        cache_dir: project_dirs.cache,
        log_level,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(os: &str, vars: &[(&str, PathBuf)]) -> ProjectDirs {
        ProjectDirs::resolve(os, Some(root().join("home")), |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone().into_os_string())
        })
        .unwrap()
    }

    /// An absolute path on whichever OS runs the test.
    fn root() -> PathBuf {
        std::env::temp_dir()
    }

    #[test]
    fn windows_keeps_data_local_and_config_roaming() {
        let vars = [
            ("LOCALAPPDATA", root().join("Local")),
            ("APPDATA", root().join("Roaming")),
        ];
        let app = |base: &str| root().join(base).join("erechnung").join("erechnung");
        assert_eq!(
            resolve("windows", &vars),
            ProjectDirs {
                config: app("Roaming").join("config"),
                data_local: app("Local").join("data"),
                cache: app("Local").join("cache"),
            }
        );
        assert!(resolve("windows", &[]).data_local.starts_with(root().join("home")));
    }

    #[test]
    fn macos_uses_library() {
        let library = root().join("home").join("Library");
        let support = library.join("Application Support").join("erechnung.erechnung");
        assert_eq!(
            resolve("macos", &[]),
            ProjectDirs {
                config: support.clone(),
                data_local: support,
                cache: library.join("Caches").join("erechnung.erechnung"),
            }
        );
    }

    #[test]
    fn linux_honours_absolute_xdg_vars_only() {
        let vars = [
            ("XDG_DATA_HOME", root().join("data")),
            ("XDG_CONFIG_HOME", PathBuf::from("relative")),
        ];
        assert_eq!(
            resolve("linux", &vars),
            ProjectDirs {
                config: root().join("home/.config/erechnung"),
                data_local: root().join("data/erechnung"),
                cache: root().join("home/.cache/erechnung"),
            }
        );
    }

    #[test]
    fn missing_home_is_reported() {
        assert_eq!(ProjectDirs::resolve("linux", None, |_| None), None);
    }
}
