use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clap::{Args, Subcommand, ValueEnum};
use erechnung_core::CoreError;
use erechnung_core::domain::{
    AllowanceCharge, CURRENCY_EUR, INVOICE_TYPE_CODE_STANDARD, Invoice, InvoiceNote, InvoiceStatus,
    LineItem, OutputMode, SkontoTerm, TaxCategory, calculate_invoice_totals, minor_to_decimal,
    validate_invoice,
};
use erechnung_core::storage::{AppPaths, Database};
use erechnung_render::{InvoiceDocument, validate_layout};
use jiff::{ToSpan, Zoned, civil::Date};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::error::{CliError, CliResult};
use crate::log::Logger;
use crate::render_io::{ExportFormat, default_artifact_path, render_artifact, write_artifact};

#[derive(Debug, Args)]
pub struct InvoiceArgs {
    #[command(subcommand)]
    pub command: InvoiceCommand,
}

#[derive(Debug, Subcommand)]
pub enum InvoiceCommand {
    /// Create (and by default finalize & export) a single invoice from SQLite master data.
    Create(Box<InvoiceCreateArgs>),

    /// Export a stored invoice (PDF/A-3b or standalone XRechnung XML) from SQLite/snapshot.
    Export(InvoiceExportArgs),
}

#[derive(Debug, Args)]
pub struct InvoiceCreateArgs {
    /// Optional JSON specification file (use '-' for stdin). CLI flags override JSON fields.
    #[arg(long)]
    pub input: Option<PathBuf>,

    /// Optional InvoiceTemplate ID or exact name to seed defaults and line items.
    #[arg(long)]
    pub template: Option<String>,

    /// SellerProfile ID (defaults to template seller or default SellerProfile).
    #[arg(long)]
    pub seller: Option<i64>,

    /// BankAccount ID (defaults to template bank or seller's default BankAccount).
    #[arg(long)]
    pub bank: Option<i64>,

    /// Client ID (defaults to template client).
    #[arg(long)]
    pub client: Option<i64>,

    /// LayoutPreset ID (defaults to template layout or default LayoutPreset).
    #[arg(long)]
    pub layout: Option<i64>,

    /// OutputMode: zugferd_en16931, xrechnung_xml, or zugferd_xrechnung.
    #[arg(long)]
    pub output_mode: Option<String>,

    /// Invoice numbering prefix (e.g. "RE").
    #[arg(long)]
    pub prefix: Option<String>,

    /// Invoice issue date (YYYY-MM-DD). Defaults to today.
    #[arg(long)]
    pub issue_date: Option<String>,

    /// Invoice due date (YYYY-MM-DD). Defaults to issue_date + payment_term_days.
    #[arg(long)]
    pub due_date: Option<String>,

    /// Payment term days (defaults to template or client default).
    #[arg(long)]
    pub payment_term_days: Option<u16>,

    /// Custom payment term text.
    #[arg(long)]
    pub payment_term_text: Option<String>,

    /// Service period start date (YYYY-MM-DD).
    #[arg(long)]
    pub service_period_start: Option<String>,

    /// Service period end date (YYYY-MM-DD).
    #[arg(long)]
    pub service_period_end: Option<String>,

    /// Buyer reference / Leitweg-ID (BT-10).
    #[arg(long)]
    pub buyer_reference: Option<String>,

    /// Buyer order reference (BT-13).
    #[arg(long)]
    pub buyer_order_reference: Option<String>,

    /// Contract reference (BT-12).
    #[arg(long)]
    pub contract_reference: Option<String>,

    /// Line item as JSON object or 'name:qty:unit:price[:tax_category[:vat_rate]]' (repeatable).
    #[arg(long = "line")]
    pub lines: Vec<String>,

    /// Save as Draft only (do not finalize, allocate sequence number, or write output file).
    #[arg(long)]
    pub draft: bool,

    /// Explicit output file path for the rendered artifact (when finalizing).
    #[arg(long, short = 'o')]
    pub output: Option<PathBuf>,

    /// Emit machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormatArg {
    Auto,
    Pdf,
    Xml,
}

impl From<ExportFormatArg> for ExportFormat {
    fn from(value: ExportFormatArg) -> Self {
        match value {
            ExportFormatArg::Auto => Self::Auto,
            ExportFormatArg::Pdf => Self::Pdf,
            ExportFormatArg::Xml => Self::Xml,
        }
    }
}

#[derive(Debug, Args)]
pub struct InvoiceExportArgs {
    /// Stored Invoice ID in SQLite.
    #[arg(long, conflicts_with = "number")]
    pub id: Option<i64>,

    /// Stored Invoice number in SQLite (e.g. "RE-2026-001").
    #[arg(long, conflicts_with = "id")]
    pub number: Option<String>,

    /// Export format: auto (invoice output_mode), pdf (PDF/A-3b), or xml (standalone CII XML).
    #[arg(long, value_enum, default_value_t = ExportFormatArg::Auto)]
    pub format: ExportFormatArg,

    /// Destination file path (defaults to <output-dir>/<invoice_number>.<ext>).
    #[arg(long, short = 'o')]
    pub output: Option<PathBuf>,

    /// Emit machine-readable JSON output.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Default, Deserialize)]
struct InvoiceInputJson {
    template: Option<String>,
    seller_id: Option<i64>,
    bank_account_id: Option<i64>,
    client_id: Option<i64>,
    layout_preset_id: Option<i64>,
    output_mode: Option<String>,
    prefix: Option<String>,
    issue_date: Option<String>,
    due_date: Option<String>,
    payment_term_days: Option<u16>,
    payment_term_text: Option<String>,
    service_period_start: Option<String>,
    service_period_end: Option<String>,
    buyer_reference: Option<String>,
    buyer_order_reference: Option<String>,
    contract_reference: Option<String>,
    skonto: Option<SkontoTerm>,
    #[serde(default)]
    prepaid_minor: i64,
    #[serde(default)]
    notes: Vec<InvoiceNote>,
    #[serde(default)]
    document_allowances_charges: Vec<AllowanceCharge>,
    #[serde(default)]
    line_items: Vec<LineItemInputJson>,
}

#[derive(Debug, Deserialize)]
struct LineItemInputJson {
    name: String,
    description: Option<String>,
    quantity: Decimal,
    #[serde(default = "default_unit_code")]
    unit_code: String,
    net_unit_price: Decimal,
    #[serde(default = "default_base_quantity")]
    base_quantity: Decimal,
    tax_category: Option<String>,
    vat_rate: Option<Decimal>,
    #[serde(default)]
    allowances_charges: Vec<AllowanceCharge>,
    service_period_start: Option<String>,
    service_period_end: Option<String>,
}

fn default_unit_code() -> String {
    "C62".to_string()
}

fn default_base_quantity() -> Decimal {
    Decimal::ONE
}

#[derive(Debug, Serialize)]
struct InvoiceCommandOutput {
    invoice_id: i64,
    status: String,
    invoice_number: Option<String>,
    output_mode: String,
    net_eur: String,
    vat_eur: String,
    gross_eur: String,
    output_path: Option<String>,
    sha256: Option<String>,
}

pub fn run(
    db: &mut Database,
    args: &InvoiceArgs,
    paths: &AppPaths,
    logger: Logger,
) -> CliResult<()> {
    match &args.command {
        InvoiceCommand::Create(create_args) => run_create(db, create_args, paths, logger),
        InvoiceCommand::Export(export_args) => run_export(db, export_args, paths, logger),
    }
}

fn parse_date_arg(raw: &str, flag: &str) -> CliResult<Date> {
    raw.trim().parse::<Date>().map_err(|e| {
        CliError::Validation(format!("invalid {flag} '{raw}' (expected YYYY-MM-DD): {e}"))
    })
}

fn load_input_json(path: &Path) -> CliResult<InvoiceInputJson> {
    let raw = if path == Path::new("-") {
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf)?;
        buf
    } else {
        std::fs::read_to_string(path)?
    };
    let parsed: InvoiceInputJson = serde_json::from_str(&raw)?;
    Ok(parsed)
}

fn lookup_template(
    db: &Database,
    id_or_name: &str,
) -> CliResult<erechnung_core::domain::InvoiceTemplate> {
    if let Ok(id) = id_or_name.trim().parse::<i64>() {
        return Ok(db.get_invoice_template(id)?);
    }
    let id: Option<i64> = db
        .connection()
        .query_row(
            "SELECT id FROM invoice_templates WHERE name = ?1",
            [id_or_name.trim()],
            |row| row.get(0),
        )
        .ok();
    let Some(id) = id else {
        return Err(CliError::Validation(format!(
            "invoice template not found: '{id_or_name}'"
        )));
    };
    Ok(db.get_invoice_template(id)?)
}

fn parse_line_spec(
    raw: &str,
    default_tax_category: TaxCategory,
    default_vat_rate: Decimal,
) -> CliResult<LineItemInputJson> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        let parsed: LineItemInputJson = serde_json::from_str(trimmed)?;
        return Ok(parsed);
    }

    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() < 4 || parts.len() > 6 {
        return Err(CliError::Validation(format!(
            "invalid --line '{raw}' (expected JSON object or 'name:qty:unit:price[:tax_category[:vat_rate]]')"
        )));
    }
    let name = parts[0].trim().to_string();
    if name.is_empty() {
        return Err(CliError::Validation("line item name must not be empty".to_string()));
    }
    let quantity = Decimal::from_str(parts[1].trim()).map_err(|e| {
        CliError::Validation(format!("invalid quantity '{}' in --line: {e}", parts[1]))
    })?;
    let unit_code = parts[2].trim().to_string();
    let net_unit_price = Decimal::from_str(parts[3].trim()).map_err(|e| {
        CliError::Validation(format!("invalid unit price '{}' in --line: {e}", parts[3]))
    })?;
    let tax_category = if parts.len() >= 5 && !parts[4].trim().is_empty() {
        Some(parts[4].trim().to_string())
    } else {
        Some(default_tax_category.code().to_string())
    };
    let vat_rate = if parts.len() == 6 && !parts[5].trim().is_empty() {
        Some(Decimal::from_str(parts[5].trim()).map_err(|e| {
            CliError::Validation(format!("invalid vat_rate '{}' in --line: {e}", parts[5]))
        })?)
    } else {
        Some(default_vat_rate)
    };

    Ok(LineItemInputJson {
        name,
        description: None,
        quantity,
        unit_code,
        net_unit_price,
        base_quantity: Decimal::ONE,
        tax_category,
        vat_rate,
        allowances_charges: Vec::new(),
        service_period_start: None,
        service_period_end: None,
    })
}

fn run_create(
    db: &mut Database,
    args: &InvoiceCreateArgs,
    paths: &AppPaths,
    logger: Logger,
) -> CliResult<()> {
    let json_in = match &args.input {
        Some(path) => load_input_json(path)?,
        None => InvoiceInputJson::default(),
    };

    let template_ref = args.template.as_deref().or(json_in.template.as_deref());
    let template = template_ref.map(|t| lookup_template(db, t)).transpose()?;

    let seller_id = args
        .seller
        .or(json_in.seller_id)
        .or_else(|| template.as_ref().map(|t| t.seller_id));
    let seller = match seller_id {
        Some(id) => db.get_seller_profile(id)?,
        None => db
            .list_seller_profiles()?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CliError::Validation(
                    "no SellerProfile found in database; specify --seller or seed a seller profile"
                        .to_string(),
                )
            })?,
    };

    let bank_id = args
        .bank
        .or(json_in.bank_account_id)
        .or_else(|| template.as_ref().map(|t| t.bank_account_id));
    let bank = match bank_id {
        Some(id) => db.get_bank_account(id)?,
        None => db
            .list_bank_accounts_for_seller(seller.id)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CliError::Validation(format!(
                    "no BankAccount found for SellerProfile {}",
                    seller.id
                ))
            })?,
    };

    let client_id = args
        .client
        .or(json_in.client_id)
        .or_else(|| template.as_ref().map(|t| t.client_id))
        .ok_or_else(|| {
            CliError::Validation(
                "missing client: provide --client <id>, --template <id|name>, or client_id in --input JSON"
                    .to_string(),
            )
        })?;
    let client = db.get_client(client_id)?;

    let layout_id = args
        .layout
        .or(json_in.layout_preset_id)
        .or_else(|| template.as_ref().map(|t| t.layout_preset_id));
    let layout = match layout_id {
        Some(id) => db.get_layout_preset(id)?,
        None => db
            .list_layout_presets()?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CliError::Validation(
                    "no LayoutPreset found in database; specify --layout or create a layout preset"
                        .to_string(),
                )
            })?,
    };

    let output_mode = match args
        .output_mode
        .as_deref()
        .or(json_in.output_mode.as_deref())
    {
        Some(raw) => OutputMode::parse(raw)?,
        None => template
            .as_ref()
            .map(|t| t.output_mode)
            .unwrap_or(OutputMode::ZugferdEn16931),
    };

    let prefix = args
        .prefix
        .clone()
        .or(json_in.prefix)
        .or_else(|| template.as_ref().map(|t| t.prefix.clone()))
        .unwrap_or_else(|| "RE".to_string());

    let payment_term_days = args
        .payment_term_days
        .or(json_in.payment_term_days)
        .or_else(|| template.as_ref().map(|t| t.payment_term_days))
        .unwrap_or(client.default_payment_term_days);

    let payment_term_text = args
        .payment_term_text
        .clone()
        .or(json_in.payment_term_text)
        .or_else(|| template.as_ref().and_then(|t| t.payment_term_text.clone()));

    let issue_date = match args.issue_date.as_deref().or(json_in.issue_date.as_deref()) {
        Some(raw) => parse_date_arg(raw, "--issue-date")?,
        None => Zoned::now().date(),
    };

    let due_date = match args.due_date.as_deref().or(json_in.due_date.as_deref()) {
        Some(raw) => parse_date_arg(raw, "--due-date")?,
        None => issue_date
            .checked_add(i64::from(payment_term_days).days())
            .map_err(|e| CliError::Validation(format!("invalid due date: {e}")))?,
    };

    let service_period_start = args
        .service_period_start
        .as_deref()
        .or(json_in.service_period_start.as_deref())
        .map(|s| parse_date_arg(s, "--service-period-start"))
        .transpose()?;
    let service_period_end = args
        .service_period_end
        .as_deref()
        .or(json_in.service_period_end.as_deref())
        .map(|s| parse_date_arg(s, "--service-period-end"))
        .transpose()?;

    let buyer_reference = args
        .buyer_reference
        .clone()
        .or(json_in.buyer_reference)
        .or_else(|| template.as_ref().and_then(|t| t.buyer_reference.clone()))
        .or_else(|| client.leitweg_id.clone());

    let buyer_order_reference = args
        .buyer_order_reference
        .clone()
        .or(json_in.buyer_order_reference);
    let contract_reference = args
        .contract_reference
        .clone()
        .or(json_in.contract_reference);

    let mut line_items = Vec::new();
    if !args.lines.is_empty() {
        for (idx, spec) in args.lines.iter().enumerate() {
            let parsed = parse_line_spec(
                spec,
                client.default_tax_category,
                client.default_vat_rate,
            )?;
            line_items.push(build_line_item(idx, parsed, &client)?);
        }
    } else if !json_in.line_items.is_empty() {
        for (idx, parsed) in json_in.line_items.into_iter().enumerate() {
            line_items.push(build_line_item(idx, parsed, &client)?);
        }
    } else if let Some(tpl) = &template {
        for (idx, line) in tpl.lines.iter().enumerate() {
            line_items.push(LineItem {
                id: 0,
                sort_order: line.sort_order,
                line_id: (idx + 1).to_string(),
                name: line.name_template.clone(),
                description: line.description_template.clone(),
                quantity: line.quantity,
                unit_code: line.unit_code.clone(),
                net_unit_price: line.net_unit_price,
                base_quantity: line.base_quantity,
                tax_category: line.tax_category,
                vat_rate: line.vat_rate,
                allowances_charges: Vec::new(),
                service_period_start: None,
                service_period_end: None,
            });
        }
    }

    if line_items.is_empty() {
        return Err(CliError::Validation(
            "invoice requires at least one line item (--line, --input JSON line_items, or --template with lines)"
                .to_string(),
        ));
    }

    let totals = calculate_invoice_totals(
        &line_items,
        &json_in.document_allowances_charges,
        json_in.prepaid_minor,
    )?;

    let draft = Invoice {
        id: 0,
        seller_id: seller.id,
        bank_account_id: bank.id,
        client_id: client.id,
        layout_preset_id: layout.id,
        output_mode,
        status: InvoiceStatus::Draft,
        prefix,
        invoice_number: None,
        type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
        currency_code: CURRENCY_EUR.to_string(),
        issue_date,
        due_date,
        service_period_start,
        service_period_end,
        buyer_reference,
        buyer_order_reference,
        contract_reference,
        payment_term_days,
        payment_term_text,
        skonto: json_in
            .skonto
            .or_else(|| template.as_ref().and_then(|t| t.skonto.clone())),
        prepaid_minor: json_in.prepaid_minor,
        notes: json_in.notes,
        line_items,
        document_allowances_charges: json_in.document_allowances_charges,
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

    if args.draft {
        let invoice_id = db.create_draft_invoice(&draft)?;
        logger.info(&format!("created draft invoice {invoice_id}"));
        let out = InvoiceCommandOutput {
            invoice_id,
            status: "draft".to_string(),
            invoice_number: None,
            output_mode: output_mode.as_str().to_string(),
            net_eur: format!("{:.2}", minor_to_decimal(draft.net_minor)),
            vat_eur: format!("{:.2}", minor_to_decimal(draft.vat_minor)),
            gross_eur: format!("{:.2}", minor_to_decimal(draft.gross_minor)),
            output_path: None,
            sha256: None,
        };
        print_invoice_output(&out, args.json)?;
        return Ok(());
    }

    // Validate before touching SQLite or allocating a sequence number.
    let report = validate_invoice(&draft, &seller, &bank, &client);
    if !report.is_valid() {
        return Err(CliError::from(CoreError::ValidationFailed(report)));
    }
    if output_mode != OutputMode::XRechnungXml {
        validate_layout(&layout)?;
    }

    let invoice_id = db.create_draft_invoice(&draft)?;
    let (finalized, snapshot) = db.finalize_invoice(invoice_id, None, None)?;
    let invoice_number = finalized
        .invoice_number
        .clone()
        .unwrap_or_else(|| format!("INV-{invoice_id}"));

    let doc = InvoiceDocument::from_snapshot(&finalized, &snapshot);
    let artifact = render_artifact(&doc, ExportFormat::Auto)?;
    let out_path = match &args.output {
        Some(p) => p.clone(),
        None => default_artifact_path(&paths.default_output_dir, &invoice_number, artifact.extension),
    };
    write_artifact(&out_path, &artifact.bytes)?;
    let out_path_str = out_path.display().to_string();
    db.set_invoice_output(invoice_id, &out_path_str, &artifact.sha256)?;

    logger.info(&format!(
        "created and finalized invoice {} (id={}) -> {}",
        invoice_number, invoice_id, out_path_str
    ));

    let out = InvoiceCommandOutput {
        invoice_id,
        status: "finalized".to_string(),
        invoice_number: Some(invoice_number),
        output_mode: finalized.output_mode.as_str().to_string(),
        net_eur: format!("{:.2}", minor_to_decimal(finalized.net_minor)),
        vat_eur: format!("{:.2}", minor_to_decimal(finalized.vat_minor)),
        gross_eur: format!("{:.2}", minor_to_decimal(finalized.gross_minor)),
        output_path: Some(out_path_str),
        sha256: Some(artifact.sha256),
    };
    print_invoice_output(&out, args.json)?;
    Ok(())
}

fn build_line_item(
    idx: usize,
    input: LineItemInputJson,
    client: &erechnung_core::domain::Client,
) -> CliResult<LineItem> {
    let tax_category = match input.tax_category.as_deref() {
        Some(raw) => TaxCategory::parse(raw)?,
        None => client.default_tax_category,
    };
    let vat_rate = match input.vat_rate {
        Some(r) => r,
        None if tax_category.requires_zero_rate() => Decimal::ZERO,
        None => client.default_vat_rate,
    };
    let service_period_start = input
        .service_period_start
        .as_deref()
        .map(|s| parse_date_arg(s, "line.service_period_start"))
        .transpose()?;
    let service_period_end = input
        .service_period_end
        .as_deref()
        .map(|s| parse_date_arg(s, "line.service_period_end"))
        .transpose()?;

    Ok(LineItem {
        id: 0,
        sort_order: idx as i32,
        line_id: (idx + 1).to_string(),
        name: input.name,
        description: input.description,
        quantity: input.quantity,
        unit_code: input.unit_code,
        net_unit_price: input.net_unit_price,
        base_quantity: input.base_quantity,
        tax_category,
        vat_rate,
        allowances_charges: input.allowances_charges,
        service_period_start,
        service_period_end,
    })
}

fn run_export(
    db: &mut Database,
    args: &InvoiceExportArgs,
    paths: &AppPaths,
    logger: Logger,
) -> CliResult<()> {
    let invoice_id = match (args.id, &args.number) {
        (Some(id), None) => id,
        (None, Some(number)) => {
            let found: Option<i64> = db
                .connection()
                .query_row(
                    "SELECT id FROM invoices WHERE invoice_number = ?1",
                    [number.trim()],
                    |row| row.get(0),
                )
                .ok();
            found.ok_or_else(|| {
                CliError::Validation(format!("invoice with number '{}' not found", number))
            })?
        }
        (None, None) => {
            return Err(CliError::Validation(
                "provide either --id <invoice_id> or --number <invoice_number>".to_string(),
            ));
        }
        (Some(_), Some(_)) => {
            return Err(CliError::Validation(
                "cannot specify both --id and --number".to_string(),
            ));
        }
    };

    let invoice = db.get_invoice(invoice_id)?;
    let format = ExportFormat::from(args.format);

    let artifact = if invoice.status == InvoiceStatus::Finalized {
        let snapshot = db.get_invoice_snapshot(invoice.id)?;
        let doc = InvoiceDocument::from_snapshot(&invoice, &snapshot);
        render_artifact(&doc, format)?
    } else {
        let seller = db.get_seller_profile(invoice.seller_id)?;
        let bank = db.get_bank_account(invoice.bank_account_id)?;
        let client = db.get_client(invoice.client_id)?;
        let layout = db.get_layout_preset(invoice.layout_preset_id)?;
        let report = validate_invoice(&invoice, &seller, &bank, &client);
        if !report.is_valid() {
            return Err(CliError::from(CoreError::ValidationFailed(report)));
        }
        let doc = InvoiceDocument {
            invoice: &invoice,
            seller: &seller,
            bank_account: &bank,
            client: &client,
            layout: &layout,
        };
        render_artifact(&doc, format)?
    };

    let stem = invoice
        .invoice_number
        .clone()
        .unwrap_or_else(|| format!("draft-{}", invoice.id));
    let out_path = match &args.output {
        Some(p) => p.clone(),
        None => default_artifact_path(&paths.default_output_dir, &stem, artifact.extension),
    };
    write_artifact(&out_path, &artifact.bytes)?;
    let out_path_str = out_path.display().to_string();

    if invoice.status == InvoiceStatus::Finalized && invoice.output_path.is_none() {
        db.set_invoice_output(invoice.id, &out_path_str, &artifact.sha256)?;
    }

    logger.info(&format!(
        "exported invoice {} -> {} (sha256={})",
        stem, out_path_str, artifact.sha256
    ));

    let out = InvoiceCommandOutput {
        invoice_id: invoice.id,
        status: invoice.status.as_str().to_string(),
        invoice_number: invoice.invoice_number,
        output_mode: invoice.output_mode.as_str().to_string(),
        net_eur: format!("{:.2}", minor_to_decimal(invoice.net_minor)),
        vat_eur: format!("{:.2}", minor_to_decimal(invoice.vat_minor)),
        gross_eur: format!("{:.2}", minor_to_decimal(invoice.gross_minor)),
        output_path: Some(out_path_str),
        sha256: Some(artifact.sha256),
    };
    print_invoice_output(&out, args.json)?;
    Ok(())
}

fn print_invoice_output(out: &InvoiceCommandOutput, json: bool) -> CliResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(out)?);
    } else {
        let num = out.invoice_number.as_deref().unwrap_or("(draft)");
        let path = out.output_path.as_deref().unwrap_or("-");
        println!(
            "Invoice {} (id={}, status={}, gross={} EUR) -> {}",
            num, out.invoice_id, out.status, out.gross_eur, path
        );
    }
    Ok(())
}
