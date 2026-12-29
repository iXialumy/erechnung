use std::path::PathBuf;

use clap::Args;
use erechnung_core::storage::{Database, import_legacy_json_files};
use serde::Serialize;

use crate::error::{CliError, CliResult};
use crate::log::Logger;

#[derive(Debug, Args)]
pub struct ImportLegacyArgs {
    /// Path to legacy PowerShell config.json.
    #[arg(long)]
    pub config: PathBuf,

    /// Optional path to legacy PowerShell state.json.
    #[arg(long)]
    pub state: Option<PathBuf>,

    /// Emit machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Serialize)]
struct ImportOutput {
    seller_id: i64,
    bank_account_id: i64,
    client_id: i64,
    layout_preset_id: i64,
    template_id: i64,
    batch_job_id: i64,
    sequences_imported: usize,
    billed_months_imported: usize,
}

pub fn run(db: &mut Database, args: &ImportLegacyArgs, logger: Logger) -> CliResult<()> {
    if !args.config.exists() {
        return Err(CliError::Runtime(format!(
            "legacy config file not found: {}",
            args.config.display()
        )));
    }
    if let Some(state_path) = &args.state
        && !state_path.exists()
    {
        return Err(CliError::Runtime(format!(
            "legacy state file not found: {}",
            state_path.display()
        )));
    }

    logger.info(&format!(
        "importing legacy JSON from {}",
        args.config.display()
    ));
    let summary = import_legacy_json_files(db, &args.config, args.state.as_deref())?;

    if args.json {
        let out = ImportOutput {
            seller_id: summary.seller_id,
            bank_account_id: summary.bank_account_id,
            client_id: summary.client_id,
            layout_preset_id: summary.layout_preset_id,
            template_id: summary.template_id,
            batch_job_id: summary.batch_job_id,
            sequences_imported: summary.sequences_imported,
            billed_months_imported: summary.billed_months_imported,
        };
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!(
            "Imported legacy data: seller_id={}, bank_account_id={}, client_id={}, layout_preset_id={}, template_id={}, batch_job_id={}, sequences={}, billed_months={}",
            summary.seller_id,
            summary.bank_account_id,
            summary.client_id,
            summary.layout_preset_id,
            summary.template_id,
            summary.batch_job_id,
            summary.sequences_imported,
            summary.billed_months_imported,
        );
    }
    Ok(())
}
