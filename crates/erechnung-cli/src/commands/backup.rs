use std::path::PathBuf;

use clap::Args;
use erechnung_core::storage::Database;

use crate::error::CliResult;
use crate::log::Logger;

#[derive(Debug, Args)]
pub struct BackupArgs {
    /// Destination path for the consistent live SQLite backup (created via VACUUM INTO).
    pub dest: PathBuf,
}

pub fn run(db: &Database, args: &BackupArgs, logger: Logger) -> CliResult<()> {
    logger.info(&format!("creating live SQLite backup at {}", args.dest.display()));
    db.vacuum_into(&args.dest)?;
    println!("Backup written to {}", args.dest.display());
    Ok(())
}
