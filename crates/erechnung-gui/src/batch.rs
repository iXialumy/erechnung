//! Batch job dry-run and immediate execution backed by SQLite.

use std::path::{Path, PathBuf};

use erechnung_core::domain::calculation::calculate_invoice_totals;
use erechnung_core::domain::validation::validate_invoice;
use erechnung_core::domain::{
    BatchJob, BatchRunStatus, BatchScheduleKind, CURRENCY_EUR, INVOICE_TYPE_CODE_STANDARD, Invoice,
    InvoiceStatus, InvoiceTemplate, LineItem,
};
use erechnung_core::error::CoreError;
use erechnung_core::storage::Database;
use erechnung_render::validate_layout;
use jiff::civil::Date;
use jiff::{ToSpan, Zoned};
use rust_decimal::Decimal;

use crate::export::finalize_and_export_draft;

#[derive(Debug, Clone)]
pub struct BatchActionReport {
    pub job_name: String,
    pub period_key: String,
    pub dry_run: bool,
    pub ok: bool,
    pub skipped: bool,
    pub summary: String,
}

/// Default `period_key` for today based on the job's schedule kind.
pub fn default_period_key(kind: BatchScheduleKind) -> String {
    let today = Zoned::now().date();
    match kind {
        BatchScheduleKind::Monthly | BatchScheduleKind::Manual => {
            format!("{:04}-{:02}", today.year(), today.month())
        }
        BatchScheduleKind::Quarterly => {
            let quarter = ((today.month() - 1) / 3) + 1;
            format!("{:04}-Q{quarter}", today.year())
        }
    }
}

fn expand_placeholders(raw: &str, period_key: &str, issue_date: Date) -> String {
    raw.replace("{period}", period_key)
        .replace("{year}", &format!("{:04}", issue_date.year()))
        .replace("{month}", &format!("{:02}", issue_date.month()))
}

fn build_draft_from_template(
    template: &InvoiceTemplate,
    job: &BatchJob,
    period_key: &str,
    issue_date: Date,
) -> Result<Invoice, String> {
    let due_date = issue_date
        .checked_add(i64::from(template.payment_term_days).days())
        .map_err(|e| format!("Invalid due date: {e}"))?;

    let line_items: Vec<LineItem> = template
        .lines
        .iter()
        .enumerate()
        .map(|(idx, line)| LineItem {
            id: 0,
            sort_order: idx as i32,
            line_id: (idx + 1).to_string(),
            name: expand_placeholders(&line.name_template, period_key, issue_date),
            description: line
                .description_template
                .as_deref()
                .map(|d| expand_placeholders(d, period_key, issue_date)),
            quantity: job.default_quantity.unwrap_or(line.quantity),
            unit_code: line.unit_code.clone(),
            net_unit_price: line.net_unit_price,
            base_quantity: if line.base_quantity.is_zero() {
                Decimal::ONE
            } else {
                line.base_quantity
            },
            tax_category: line.tax_category,
            vat_rate: line.vat_rate,
            allowances_charges: Vec::new(),
            service_period_start: None,
            service_period_end: None,
        })
        .collect();

    let totals = calculate_invoice_totals(&line_items, &[], 0)
        .map_err(|e| format!("Calculation error: {e}"))?;

    Ok(Invoice {
        id: 0,
        seller_id: template.seller_id,
        bank_account_id: template.bank_account_id,
        client_id: template.client_id,
        layout_preset_id: template.layout_preset_id,
        output_mode: template.output_mode,
        status: InvoiceStatus::Draft,
        prefix: template.prefix.clone(),
        invoice_number: None,
        type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
        currency_code: CURRENCY_EUR.to_string(),
        issue_date,
        due_date,
        service_period_start: None,
        service_period_end: None,
        buyer_reference: template.buyer_reference.clone(),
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
        template_version: "1.0.0".to_string(),
        created_at: String::new(),
        finalized_at: None,
    })
}

/// Validate a batch job for `period_key` without allocating any sequence number or writing to DB.
pub fn dry_run_batch_job(db: &Database, job: &BatchJob, period_key: &str) -> BatchActionReport {
    let run = (|| -> Result<String, String> {
        let template = db
            .get_invoice_template(job.template_id)
            .map_err(|e| format!("Template #{}: {e}", job.template_id))?;
        let seller = db
            .get_seller_profile(template.seller_id)
            .map_err(|e| format!("Seller #{}: {e}", template.seller_id))?;
        let bank = db
            .get_bank_account(template.bank_account_id)
            .map_err(|e| format!("Bank #{}: {e}", template.bank_account_id))?;
        let client = db
            .get_client(template.client_id)
            .map_err(|e| format!("Client #{}: {e}", template.client_id))?;
        let layout = db
            .get_layout_preset(template.layout_preset_id)
            .map_err(|e| format!("Layout #{}: {e}", template.layout_preset_id))?;

        let issue_date = Zoned::now().date();
        let draft = build_draft_from_template(&template, job, period_key, issue_date)?;
        let report = validate_invoice(&draft, &seller, &bank, &client);
        if !report.is_valid() {
            return Err(format!(
                "Validation failed ({} error(s)): {}",
                report.error_count(),
                report.summary()
            ));
        }
        validate_layout(&layout).map_err(|e| format!("Layout invalid: {e}"))?;

        let existing = db
            .list_batch_runs(job.id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|r| r.period_key == period_key);
        let idempotency_note = match existing {
            Some(r) => format!(
                " (already ran for {period_key} with status {}; Run Now requires Force)",
                r.status.as_str()
            ),
            None => String::new(),
        };

        Ok(format!(
            "Dry run OK for '{}' ({period_key}): {} line(s), gross {:.2} EUR, mode {}{idempotency_note}",
            client.name,
            draft.line_items.len(),
            draft.gross_minor as f64 / 100.0,
            draft.output_mode.as_str(),
        ))
    })();

    match run {
        Ok(summary) => BatchActionReport {
            job_name: job.name.clone(),
            period_key: period_key.to_string(),
            dry_run: true,
            ok: true,
            skipped: false,
            summary,
        },
        Err(err) => BatchActionReport {
            job_name: job.name.clone(),
            period_key: period_key.to_string(),
            dry_run: true,
            ok: false,
            skipped: false,
            summary: err,
        },
    }
}

/// Execute a batch job for `period_key`, recording `BatchRun` status and emitting the artifact.
pub fn run_batch_job_now(
    db: &mut Database,
    job: &BatchJob,
    period_key: &str,
    force: bool,
    default_output_dir: &Path,
) -> BatchActionReport {
    let run_id = match db.start_batch_run(job.id, period_key, force) {
        Ok(id) => id,
        Err(CoreError::BatchPeriodAlreadyRun { period_key, .. }) => {
            return BatchActionReport {
                job_name: job.name.clone(),
                period_key: period_key.clone(),
                dry_run: false,
                ok: false,
                skipped: true,
                summary: format!(
                    "Skipped: already ran for period '{period_key}' (enable Force to re-run)"
                ),
            };
        }
        Err(e) => {
            return BatchActionReport {
                job_name: job.name.clone(),
                period_key: period_key.to_string(),
                dry_run: false,
                ok: false,
                skipped: false,
                summary: e.to_string(),
            };
        }
    };

    let result = (|| -> Result<(i64, String), String> {
        let template = db
            .get_invoice_template(job.template_id)
            .map_err(|e| format!("Template #{}: {e}", job.template_id))?;
        let issue_date = Zoned::now().date();
        let draft = build_draft_from_template(&template, job, period_key, issue_date)?;
        let out_dir: PathBuf = job
            .output_dir_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_output_dir.to_path_buf());
        let outcome = finalize_and_export_draft(db, &draft, &out_dir)?;
        let number = outcome
            .invoice
            .invoice_number
            .clone()
            .unwrap_or_else(|| format!("#{}", outcome.invoice.id));
        Ok((
            outcome.invoice.id,
            format!("Exported {number} to {}", outcome.output_path.display()),
        ))
    })();

    match result {
        Ok((invoice_id, summary)) => {
            let _ =
                db.complete_batch_run(run_id, Some(invoice_id), BatchRunStatus::Succeeded, None);
            BatchActionReport {
                job_name: job.name.clone(),
                period_key: period_key.to_string(),
                dry_run: false,
                ok: true,
                skipped: false,
                summary,
            }
        }
        Err(err) => {
            let _ = db.complete_batch_run(run_id, None, BatchRunStatus::Failed, Some(&err));
            BatchActionReport {
                job_name: job.name.clone(),
                period_key: period_key.to_string(),
                dry_run: false,
                ok: false,
                skipped: false,
                summary: err,
            }
        }
    }
}
