use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use erechnung_core::CoreError;
use erechnung_core::domain::{
    BatchJob, BatchRunStatus, BatchScheduleKind, CURRENCY_EUR, INVOICE_TYPE_CODE_STANDARD, Invoice,
    InvoiceStatus, LineItem, calculate_invoice_totals, format_invoice_number, minor_to_decimal,
    validate_invoice,
};
use erechnung_core::storage::{AppPaths, Database};
use erechnung_render::{InvoiceDocument, validate_layout};
use jiff::{ToSpan, Zoned, civil::Date};
use serde::Serialize;

use crate::error::{CliError, CliResult};
use crate::log::Logger;
use crate::period::Period;
use crate::render_io::{ExportFormat, default_artifact_path, render_artifact, write_artifact};

#[derive(Debug, Args)]
pub struct BatchArgs {
    #[command(subcommand)]
    pub command: BatchCommand,
}

#[derive(Debug, Subcommand)]
pub enum BatchCommand {
    /// List stored BatchJobs and their most recent BatchRun status.
    List(BatchListArgs),

    /// Execute stored BatchJobs headlessly from SQLite.
    Run(BatchRunArgs),
}

#[derive(Debug, Args)]
pub struct BatchListArgs {
    /// Emit machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct BatchRunArgs {
    /// Run only the named BatchJob(s) (repeatable). Defaults to all enabled jobs.
    #[arg(long = "job")]
    pub jobs: Vec<String>,

    /// Explicit billing period (YYYY-MM or YYYY-Q#). Defaults to current month/quarter.
    #[arg(long)]
    pub period: Option<String>,

    /// Only run enabled scheduled jobs (Monthly/Quarterly) not yet succeeded for the period.
    #[arg(long)]
    pub due_only: bool,

    /// Validate and render in memory without allocating sequence numbers or mutating DB/files.
    #[arg(long)]
    pub dry_run: bool,

    /// Re-run even if a BatchRun already exists for (batch_job_id, period_key).
    #[arg(long)]
    pub force: bool,

    /// Override invoice issue date (YYYY-MM-DD). Defaults to today.
    #[arg(long)]
    pub issue_date: Option<String>,

    /// Emit machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Serialize)]
struct BatchListEntry {
    id: i64,
    name: String,
    template_id: i64,
    enabled: bool,
    schedule_kind: String,
    last_period: Option<String>,
    last_status: Option<String>,
    last_invoice_id: Option<i64>,
    last_finished_at: Option<String>,
    last_error: Option<String>,
}

#[derive(Debug, Serialize)]
struct BatchJobOutcome {
    job_id: i64,
    job_name: String,
    period_key: String,
    outcome: String,
    invoice_id: Option<i64>,
    invoice_number: Option<String>,
    output_path: Option<String>,
    sha256: Option<String>,
    gross_eur: Option<String>,
    message: Option<String>,
}

pub fn run(
    db: &mut Database,
    args: &BatchArgs,
    paths: &AppPaths,
    cli_output_dir: Option<&Path>,
    logger: Logger,
) -> CliResult<()> {
    match &args.command {
        BatchCommand::List(list_args) => run_list(db, list_args),
        BatchCommand::Run(run_args) => run_batch(db, run_args, paths, cli_output_dir, logger),
    }
}

fn run_list(db: &Database, args: &BatchListArgs) -> CliResult<()> {
    let jobs = db.list_batch_jobs()?;
    let mut entries = Vec::with_capacity(jobs.len());
    for job in jobs {
        let runs = db.list_batch_runs(job.id)?;
        let last = runs.first();
        entries.push(BatchListEntry {
            id: job.id,
            name: job.name,
            template_id: job.template_id,
            enabled: job.enabled,
            schedule_kind: job.schedule_kind.as_str().to_string(),
            last_period: last.map(|r| r.period_key.clone()),
            last_status: last.map(|r| r.status.as_str().to_string()),
            last_invoice_id: last.and_then(|r| r.invoice_id),
            last_finished_at: last.and_then(|r| r.finished_at.clone()),
            last_error: last.and_then(|r| r.error_message.clone()),
        });
    }

    if args.json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
        return Ok(());
    }

    if entries.is_empty() {
        println!("No batch jobs found.");
        return Ok(());
    }

    println!(
        "{:<4} {:<30} {:<10} {:<8} {:<10} {:<10} INVOICE_ID",
        "ID", "NAME", "SCHEDULE", "ENABLED", "LAST_PER", "STATUS"
    );
    for entry in &entries {
        let inv = entry
            .last_invoice_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_string());
        println!(
            "{:<4} {:<30} {:<10} {:<8} {:<10} {:<10} {}",
            entry.id,
            entry.name,
            entry.schedule_kind,
            if entry.enabled { "yes" } else { "no" },
            entry.last_period.as_deref().unwrap_or("-"),
            entry.last_status.as_deref().unwrap_or("never"),
            inv,
        );
    }
    Ok(())
}

fn run_batch(
    db: &mut Database,
    args: &BatchRunArgs,
    paths: &AppPaths,
    cli_output_dir: Option<&Path>,
    logger: Logger,
) -> CliResult<()> {
    let explicit_period = args
        .period
        .as_deref()
        .map(Period::parse)
        .transpose()?;

    let issue_date = match &args.issue_date {
        Some(raw) => raw.parse::<Date>().map_err(|e| {
            CliError::Validation(format!(
                "invalid --issue-date '{raw}' (expected YYYY-MM-DD): {e}"
            ))
        })?,
        None => Zoned::now().date(),
    };

    let all_jobs = db.list_batch_jobs()?;
    let selected: Vec<BatchJob> = if !args.jobs.is_empty() {
        let mut matched = Vec::with_capacity(args.jobs.len());
        for requested in &args.jobs {
            let job = all_jobs
                .iter()
                .find(|j| j.name == *requested)
                .ok_or_else(|| {
                    CliError::Validation(format!("unknown batch job '{requested}'"))
                })?;
            matched.push(job.clone());
        }
        matched
    } else {
        all_jobs.into_iter().filter(|j| j.enabled).collect()
    };

    let mut outcomes = Vec::new();
    let mut succeeded = 0usize;
    let mut skipped = 0usize;
    let mut failures: Vec<CliError> = Vec::new();

    for job in selected {
        if args.due_only && job.schedule_kind == BatchScheduleKind::Manual {
            logger.debug(&format!("skipping manual job '{}' under --due-only", job.name));
            continue;
        }

        let period = explicit_period.unwrap_or_else(|| match job.schedule_kind {
            BatchScheduleKind::Quarterly => Period::quarterly_from_date(issue_date),
            BatchScheduleKind::Monthly | BatchScheduleKind::Manual => {
                Period::monthly_from_date(issue_date)
            }
        });
        let period_key = period.key();

        if args.due_only && !args.force {
            let runs = db.list_batch_runs(job.id)?;
            let already_succeeded = runs
                .iter()
                .any(|r| r.period_key == period_key && r.status == BatchRunStatus::Succeeded);
            if already_succeeded {
                logger.info(&format!(
                    "job '{}' already succeeded for period '{}' (--due-only), skipping",
                    job.name, period_key
                ));
                skipped += 1;
                outcomes.push(BatchJobOutcome {
                    job_id: job.id,
                    job_name: job.name.clone(),
                    period_key,
                    outcome: "skipped".to_string(),
                    invoice_id: None,
                    invoice_number: None,
                    output_path: None,
                    sha256: None,
                    gross_eur: None,
                    message: Some("already succeeded for period".to_string()),
                });
                continue;
            }
        }

        let target_dir = resolve_job_output_dir(cli_output_dir, &job, paths);

        if args.dry_run {
            match run_job_dry(db, &job, period, issue_date, &target_dir, args.force, logger) {
                Ok(outcome) => {
                    if outcome.outcome == "skipped" {
                        skipped += 1;
                    } else {
                        succeeded += 1;
                    }
                    outcomes.push(outcome);
                }
                Err(err) => {
                    logger.error(&format!("dry-run failed for '{}': {err}", job.name));
                    outcomes.push(BatchJobOutcome {
                        job_id: job.id,
                        job_name: job.name.clone(),
                        period_key,
                        outcome: "failed".to_string(),
                        invoice_id: None,
                        invoice_number: None,
                        output_path: None,
                        sha256: None,
                        gross_eur: None,
                        message: Some(err.to_string()),
                    });
                    failures.push(err);
                }
            }
        } else {
            match db.start_batch_run(job.id, &period_key, args.force) {
                Err(CoreError::BatchPeriodAlreadyRun { .. }) => {
                    logger.info(&format!(
                        "job '{}' already ran for period '{}', skipping (use --force to override)",
                        job.name, period_key
                    ));
                    skipped += 1;
                    outcomes.push(BatchJobOutcome {
                        job_id: job.id,
                        job_name: job.name.clone(),
                        period_key,
                        outcome: "skipped".to_string(),
                        invoice_id: None,
                        invoice_number: None,
                        output_path: None,
                        sha256: None,
                        gross_eur: None,
                        message: Some("already ran for period".to_string()),
                    });
                }
                Err(err) => {
                    let cli_err = CliError::from(err);
                    logger.error(&format!("failed to start job '{}': {cli_err}", job.name));
                    outcomes.push(BatchJobOutcome {
                        job_id: job.id,
                        job_name: job.name.clone(),
                        period_key,
                        outcome: "failed".to_string(),
                        invoice_id: None,
                        invoice_number: None,
                        output_path: None,
                        sha256: None,
                        gross_eur: None,
                        message: Some(cli_err.to_string()),
                    });
                    failures.push(cli_err);
                }
                Ok(run_id) => {
                    match run_job_live(db, &job, period, issue_date, &target_dir, logger) {
                        Ok(outcome) => {
                            db.complete_batch_run(
                                run_id,
                                outcome.invoice_id,
                                BatchRunStatus::Succeeded,
                                None,
                            )?;
                            succeeded += 1;
                            outcomes.push(outcome);
                        }
                        Err((err, maybe_invoice_id)) => {
                            let msg = err.to_string();
                            let _ = db.complete_batch_run(
                                run_id,
                                maybe_invoice_id,
                                BatchRunStatus::Failed,
                                Some(&msg),
                            );
                            logger.error(&format!("job '{}' failed: {msg}", job.name));
                            outcomes.push(BatchJobOutcome {
                                job_id: job.id,
                                job_name: job.name.clone(),
                                period_key,
                                outcome: "failed".to_string(),
                                invoice_id: maybe_invoice_id,
                                invoice_number: None,
                                output_path: None,
                                sha256: None,
                                gross_eur: None,
                                message: Some(msg),
                            });
                            failures.push(err);
                        }
                    }
                }
            }
        }
    }

    if args.json {
        println!("{}", serde_json::to_string_pretty(&outcomes)?);
    } else if outcomes.is_empty() {
        println!("No matching batch jobs to run.");
    } else {
        for o in &outcomes {
            match o.outcome.as_str() {
                "succeeded" | "dry_run_ok" => {
                    println!(
                        "[{}] {} ({}) -> {} ({} EUR) {}",
                        o.outcome,
                        o.job_name,
                        o.period_key,
                        o.invoice_number.as_deref().unwrap_or("-"),
                        o.gross_eur.as_deref().unwrap_or("-"),
                        o.output_path.as_deref().unwrap_or(""),
                    );
                }
                "skipped" => {
                    println!(
                        "[skipped] {} ({}): {}",
                        o.job_name,
                        o.period_key,
                        o.message.as_deref().unwrap_or("already ran")
                    );
                }
                _ => {
                    println!(
                        "[failed] {} ({}): {}",
                        o.job_name,
                        o.period_key,
                        o.message.as_deref().unwrap_or("unknown error")
                    );
                }
            }
        }
    }

    if failures.is_empty() {
        return Ok(());
    }

    let failed = failures.len();
    if succeeded > 0 || skipped > 0 {
        return Err(CliError::PartialBatch(format!(
            "batch completed with partial failures: {succeeded} succeeded, {skipped} skipped, {failed} failed"
        )));
    }

    let all_validation = failures
        .iter()
        .all(|e| matches!(e, CliError::Validation(_)));
    let detail = failures
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    if all_validation {
        Err(CliError::Validation(format!(
            "batch failed ({failed} job(s)): {detail}"
        )))
    } else {
        Err(CliError::Runtime(format!(
            "batch failed ({failed} job(s)): {detail}"
        )))
    }
}

fn resolve_job_output_dir(
    cli_output_dir: Option<&Path>,
    job: &BatchJob,
    paths: &AppPaths,
) -> PathBuf {
    if let Some(dir) = cli_output_dir {
        return dir.to_path_buf();
    }
    if let Some(override_dir) = &job.output_dir_override {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    paths.default_output_dir.clone()
}

fn build_draft_from_job(
    db: &Database,
    job: &BatchJob,
    period: Period,
    issue_date: Date,
) -> CliResult<(
    Invoice,
    erechnung_core::domain::SellerProfile,
    erechnung_core::domain::BankAccount,
    erechnung_core::domain::Client,
    erechnung_core::domain::LayoutPreset,
)> {
    let template = db.get_invoice_template(job.template_id)?;
    let seller = db.get_seller_profile(template.seller_id)?;
    let bank = db.get_bank_account(template.bank_account_id)?;
    let client = db.get_client(template.client_id)?;
    let layout = db.get_layout_preset(template.layout_preset_id)?;

    let (service_start, service_end) = period.date_range()?;
    let due_date = issue_date
        .checked_add(i64::from(template.payment_term_days).days())
        .map_err(|e| CliError::Validation(format!("invalid due date: {e}")))?;

    let line_items: Vec<LineItem> = template
        .lines
        .iter()
        .enumerate()
        .map(|(idx, line)| LineItem {
            id: 0,
            sort_order: line.sort_order,
            line_id: (idx + 1).to_string(),
            name: period.expand_template(&line.name_template),
            description: line
                .description_template
                .as_deref()
                .map(|d| period.expand_template(d)),
            quantity: job.default_quantity.unwrap_or(line.quantity),
            unit_code: line.unit_code.clone(),
            net_unit_price: line.net_unit_price,
            base_quantity: line.base_quantity,
            tax_category: line.tax_category,
            vat_rate: line.vat_rate,
            allowances_charges: Vec::new(),
            service_period_start: None,
            service_period_end: None,
        })
        .collect();

    let totals = calculate_invoice_totals(&line_items, &[], 0)?;

    let buyer_reference = template
        .buyer_reference
        .clone()
        .or_else(|| client.leitweg_id.clone());

    let draft = Invoice {
        id: 0,
        seller_id: seller.id,
        bank_account_id: bank.id,
        client_id: client.id,
        layout_preset_id: layout.id,
        output_mode: template.output_mode,
        status: InvoiceStatus::Draft,
        prefix: template.prefix.clone(),
        invoice_number: None,
        type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
        currency_code: CURRENCY_EUR.to_string(),
        issue_date,
        due_date,
        service_period_start: Some(service_start),
        service_period_end: Some(service_end),
        buyer_reference,
        buyer_order_reference: None,
        contract_reference: None,
        payment_term_days: template.payment_term_days,
        payment_term_text: template.payment_term_text.clone(),
        skonto: template.skonto.clone(),
        prepaid_minor: 0,
        notes: Vec::new(),
        line_items,
        document_allowances_charges: Vec::new(),
        net_minor: totals.net_minor,
        vat_minor: totals.vat_minor,
        gross_minor: totals.gross_minor,
        due_payable_minor: totals.due_payable_minor,
        output_path: None,
        sha256: None,
        template_version: layout.template_version.clone(),
        created_at: String::new(),
        finalized_at: None,
    };

    Ok((draft, seller, bank, client, layout))
}

fn run_job_dry(
    db: &Database,
    job: &BatchJob,
    period: Period,
    issue_date: Date,
    output_dir: &Path,
    force: bool,
    logger: Logger,
) -> CliResult<BatchJobOutcome> {
    let period_key = period.key();
    if !force {
        let runs = db.list_batch_runs(job.id)?;
        if runs.iter().any(|r| r.period_key == period_key) {
            logger.info(&format!(
                "[dry-run] job '{}' already ran for '{}', would skip",
                job.name, period_key
            ));
            return Ok(BatchJobOutcome {
                job_id: job.id,
                job_name: job.name.clone(),
                period_key,
                outcome: "skipped".to_string(),
                invoice_id: None,
                invoice_number: None,
                output_path: None,
                sha256: None,
                gross_eur: None,
                message: Some("already ran for period".to_string()),
            });
        }
    }

    let (mut draft, seller, bank, client, layout) =
        build_draft_from_job(db, job, period, issue_date)?;

    let year = i32::from(issue_date.year());
    let next_counter = db
        .get_invoice_sequence(seller.id, &draft.prefix, year)?
        .map(|s| s.last_number + 1)
        .unwrap_or(1);
    let predicted_number = format_invoice_number(&draft.prefix, year, next_counter);
    draft.invoice_number = Some(predicted_number.clone());

    let report = validate_invoice(&draft, &seller, &bank, &client);
    if !report.is_valid() {
        return Err(CliError::from(CoreError::ValidationFailed(report)));
    }
    validate_layout(&layout)?;

    let doc = InvoiceDocument {
        invoice: &draft,
        seller: &seller,
        bank_account: &bank,
        client: &client,
        layout: &layout,
    };
    let artifact = render_artifact(&doc, ExportFormat::Auto)?;
    let target_path = default_artifact_path(output_dir, &predicted_number, artifact.extension);

    logger.info(&format!(
        "[dry-run] job '{}' validated and rendered ({} bytes) -> {}",
        job.name,
        artifact.bytes.len(),
        target_path.display()
    ));

    Ok(BatchJobOutcome {
        job_id: job.id,
        job_name: job.name.clone(),
        period_key,
        outcome: "dry_run_ok".to_string(),
        invoice_id: None,
        invoice_number: Some(predicted_number),
        output_path: Some(target_path.display().to_string()),
        sha256: Some(artifact.sha256),
        gross_eur: Some(format!("{:.2}", minor_to_decimal(draft.gross_minor))),
        message: Some("dry run (no DB or file changes)".to_string()),
    })
}

fn run_job_live(
    db: &mut Database,
    job: &BatchJob,
    period: Period,
    issue_date: Date,
    output_dir: &Path,
    logger: Logger,
) -> Result<BatchJobOutcome, (CliError, Option<i64>)> {
    let period_key = period.key();
    let (draft, seller, bank, client, layout) =
        build_draft_from_job(db, job, period, issue_date).map_err(|e| (e, None))?;

    // Validate before touching SQLite or burning a sequence number.
    let report = validate_invoice(&draft, &seller, &bank, &client);
    if !report.is_valid() {
        return Err((CliError::from(CoreError::ValidationFailed(report)), None));
    }
    validate_layout(&layout).map_err(|e| (CliError::from(e), None))?;

    let invoice_id = db
        .create_draft_invoice(&draft)
        .map_err(|e| (CliError::from(e), None))?;

    let (finalized, snapshot) = db
        .finalize_invoice(invoice_id, None, None)
        .map_err(|e| (CliError::from(e), Some(invoice_id)))?;

    let invoice_number = finalized
        .invoice_number
        .clone()
        .unwrap_or_else(|| format!("INV-{invoice_id}"));

    // Render and write artifact outside any open SQLite transaction (ADR 0002).
    let doc = InvoiceDocument::from_snapshot(&finalized, &snapshot);
    let artifact =
        render_artifact(&doc, ExportFormat::Auto).map_err(|e| (e, Some(invoice_id)))?;

    let output_path = default_artifact_path(output_dir, &invoice_number, artifact.extension);
    write_artifact(&output_path, &artifact.bytes).map_err(|e| (e, Some(invoice_id)))?;

    let output_path_str = output_path.display().to_string();
    db.set_invoice_output(invoice_id, &output_path_str, &artifact.sha256)
        .map_err(|e| (CliError::from(e), Some(invoice_id)))?;

    logger.info(&format!(
        "job '{}' generated {} -> {}",
        job.name, invoice_number, output_path_str
    ));

    Ok(BatchJobOutcome {
        job_id: job.id,
        job_name: job.name.clone(),
        period_key,
        outcome: "succeeded".to_string(),
        invoice_id: Some(invoice_id),
        invoice_number: Some(invoice_number),
        output_path: Some(output_path_str),
        sha256: Some(artifact.sha256),
        gross_eur: Some(format!("{:.2}", minor_to_decimal(finalized.gross_minor))),
        message: None,
    })
}
