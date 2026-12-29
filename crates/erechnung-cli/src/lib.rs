//! Headless CLI for `erechnung` (ZUGFeRD 2.3 EN 16931 & XRechnung 3.0).

pub mod commands;
pub mod error;
pub mod log;
pub mod period;
pub mod render_io;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use erechnung_core::storage::{BootstrapOverrides, Database, EnvOverrides, resolve_paths};

use crate::commands::{
    backup::BackupArgs, batch::BatchArgs, import_legacy::ImportLegacyArgs, invoice::InvoiceArgs,
};
use crate::error::CliResult;
use crate::log::{LogLevel, Logger};

#[derive(Debug, Parser)]
#[command(
    name = "erechnung-cli",
    version,
    about = "Headless CLI for E-Rechnung batch execution, single-invoice creation/export, SQLite backup, and legacy JSON import."
)]
pub struct Cli {
    /// Override path to the SQLite database file (precedence: CLI > ERECHNUNG_DB > config.toml > OS default).
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,

    /// Override path to host bootstrap config.toml (precedence: CLI > ERECHNUNG_CONFIG > OS default).
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Override default output directory (precedence: CLI > ERECHNUNG_OUTPUT_DIR > config.toml > OS default).
    #[arg(long, global = true)]
    pub output_dir: Option<PathBuf>,

    /// Log verbosity (off, error, warn, info, debug, trace).
    #[arg(long, global = true)]
    pub log_level: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List and execute stored BatchJobs.
    Batch(BatchArgs),

    /// Create or export individual invoices outside BatchJobs.
    Invoice(InvoiceArgs),

    /// Create a consistent live SQLite backup via VACUUM INTO.
    Backup(BackupArgs),

    /// One-time import of legacy PowerShell config.json and optional state.json into SQLite.
    ImportLegacy(ImportLegacyArgs),
}

pub fn run(cli: Cli) -> CliResult<()> {
    let overrides = BootstrapOverrides {
        database_path: cli.db.clone(),
        config_path: cli.config.clone(),
        default_output_dir: cli.output_dir.clone(),
        log_level: cli.log_level.clone(),
    };
    let env = EnvOverrides::from_process_env();
    let paths = resolve_paths(&overrides, &env)?;

    let log_level = LogLevel::parse(&paths.log_level)?;
    let logger = Logger::new(log_level);

    logger.debug(&format!(
        "resolved paths: db={}, config={}, output_dir={}, log_level={}",
        paths.database_path.display(),
        paths.config_path.display(),
        paths.default_output_dir.display(),
        paths.log_level
    ));

    let mut db = Database::open(&paths.database_path)?;

    match &cli.command {
        Command::Batch(args) => {
            commands::batch::run(&mut db, args, &paths, cli.output_dir.as_deref(), logger)
        }
        Command::Invoice(args) => commands::invoice::run(&mut db, args, &paths, logger),
        Command::Backup(args) => commands::backup::run(&db, args, logger),
        Command::ImportLegacy(args) => commands::import_legacy::run(&mut db, args, logger),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn verify_clap_command_tree() {
        Cli::command().debug_assert();
    }
}
