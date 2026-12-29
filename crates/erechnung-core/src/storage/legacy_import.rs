use jiff::Timestamp;
use rusqlite::{TransactionBehavior, params};
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

use crate::domain::types::{
    BankAccount, BatchJob, BatchScheduleKind, Client, ElectronicAddress, InvoiceTemplate,
    LayoutPreset, OutputMode, PostalAddress, SellerContact, SellerProfile, TaxCategory,
    TemplateLineItem,
};
use crate::domain::validation::validate_iban;
use crate::error::{CoreError, CoreResult};
use crate::storage::db::Database;
use crate::storage::repository::{
    insert_bank_tx, insert_batch_job_tx, insert_client_tx, insert_invoice_template_tx,
    insert_layout_preset_tx, insert_seller_tx, set_sequence_floor_tx,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConfig {
    seller: LegacySeller,
    buyer: LegacyBuyer,
    bank: LegacyBank,
    invoice: LegacyInvoice,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacySeller {
    name: String,
    subtitle: Option<String>,
    street: String,
    postal_code: String,
    city: String,
    country_code: String,
    vat_id: Option<String>,
    tax_number: Option<String>,
    email: Option<String>,
    phone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyBuyer {
    name: String,
    street: String,
    postal_code: String,
    city: String,
    country_code: String,
    vat_id: Option<String>,
    leitweg_id: Option<String>,
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyBank {
    bank_name: String,
    account_holder: String,
    iban: String,
    bic: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyInvoice {
    hourly_rate: Decimal,
    vat_rate: Decimal,
    payment_term_days: u16,
    payment_term_text: Option<String>,
    line_item_template: String,
    prefix: String,
    output_directory: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyState {
    #[serde(default)]
    years: BTreeMap<String, i64>,
    #[serde(default)]
    months: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyImportSummary {
    pub seller_id: i64,
    pub bank_account_id: i64,
    pub client_id: i64,
    pub layout_preset_id: i64,
    pub template_id: i64,
    pub batch_job_id: i64,
    pub sequences_imported: usize,
    pub billed_months_imported: usize,
}

fn require_non_empty(value: &str, field: &str) -> CoreResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(CoreError::LegacyImport(format!(
            "required field '{field}' is empty"
        )));
    }
    Ok(trimmed.to_string())
}

fn normalize_country(raw: &str, field: &str) -> CoreResult<String> {
    let code = raw.trim().to_uppercase();
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(CoreError::LegacyImport(format!(
            "invalid country code '{raw}' in '{field}'"
        )));
    }
    Ok(code)
}

/// One-time import of legacy PowerShell `config.json` and optional `state.json` files into SQLite.
pub fn import_legacy_json_files(
    db: &mut Database,
    config_path: &Path,
    state_path: Option<&Path>,
) -> CoreResult<LegacyImportSummary> {
    let config_raw = std::fs::read_to_string(config_path)?;
    let state_raw = match state_path {
        Some(p) if p.exists() => Some(std::fs::read_to_string(p)?),
        _ => None,
    };
    import_legacy_json_str(db, &config_raw, state_raw.as_deref())
}

/// One-time import of legacy PowerShell `config.json` and optional `state.json` content into SQLite
/// inside a single atomic `BEGIN IMMEDIATE` transaction.
pub fn import_legacy_json_str(
    db: &mut Database,
    config_json: &str,
    state_json: Option<&str>,
) -> CoreResult<LegacyImportSummary> {
    // Strip optional UTF-8 BOM from Windows PowerShell files
    let cfg: LegacyConfig = serde_json::from_str(config_json.trim_start_matches('\u{feff}'))?;
    let state: LegacyState = match state_json {
        Some(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(raw.trim_start_matches('\u{feff}'))?
        }
        _ => LegacyState::default(),
    };

    let seller_name = require_non_empty(&cfg.seller.name, "seller.name")?;
    let seller_street = require_non_empty(&cfg.seller.street, "seller.street")?;
    let seller_postal = require_non_empty(&cfg.seller.postal_code, "seller.postalCode")?;
    let seller_city = require_non_empty(&cfg.seller.city, "seller.city")?;
    let seller_country = normalize_country(&cfg.seller.country_code, "seller.countryCode")?;

    let buyer_name = require_non_empty(&cfg.buyer.name, "buyer.name")?;
    let buyer_street = require_non_empty(&cfg.buyer.street, "buyer.street")?;
    let buyer_postal = require_non_empty(&cfg.buyer.postal_code, "buyer.postalCode")?;
    let buyer_city = require_non_empty(&cfg.buyer.city, "buyer.city")?;
    let buyer_country = normalize_country(&cfg.buyer.country_code, "buyer.countryCode")?;

    let clean_iban: String = cfg
        .bank
        .iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if !validate_iban(&clean_iban) {
        return Err(CoreError::LegacyImport(format!(
            "invalid IBAN '{}' in bank.iban",
            cfg.bank.iban
        )));
    }

    if cfg.invoice.hourly_rate <= Decimal::ZERO {
        return Err(CoreError::LegacyImport(
            "invoice.hourlyRate must be positive".to_string(),
        ));
    }
    if cfg.invoice.vat_rate < Decimal::ZERO || cfg.invoice.vat_rate > Decimal::from(100) {
        return Err(CoreError::LegacyImport(
            "invoice.vatRate must be between 0 and 100".to_string(),
        ));
    }
    let prefix = require_non_empty(&cfg.invoice.prefix, "invoice.prefix")?;
    let line_template =
        require_non_empty(&cfg.invoice.line_item_template, "invoice.lineItemTemplate")?;

    let tax_category = if cfg.invoice.vat_rate.is_zero() {
        TaxCategory::ExemptKleinunternehmer
    } else {
        TaxCategory::Standard
    };

    let seller_email = cfg
        .seller
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let seller_contact = seller_email.as_ref().map(|email| SellerContact {
        name: seller_name.clone(),
        phone: cfg.seller.phone.clone().unwrap_or_default(),
        email: email.clone(),
    });

    let seller_profile = SellerProfile {
        id: 0,
        name: seller_name,
        subtitle: cfg.seller.subtitle,
        address: PostalAddress {
            street: seller_street,
            additional_line: None,
            postal_code: seller_postal,
            city: seller_city,
            country_code: seller_country,
        },
        vat_id: cfg
            .seller
            .vat_id
            .map(|v| v.trim().replace(' ', "").to_uppercase())
            .filter(|v| !v.is_empty()),
        tax_number: cfg
            .seller
            .tax_number
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        contact: seller_contact,
        electronic_address: seller_email.map(ElectronicAddress::email),
        is_default: true,
    };

    let client = Client {
        id: 0,
        name: buyer_name.clone(),
        address: PostalAddress {
            street: buyer_street,
            additional_line: None,
            postal_code: buyer_postal,
            city: buyer_city,
            country_code: buyer_country,
        },
        vat_id: cfg
            .buyer
            .vat_id
            .map(|v| v.trim().replace(' ', "").to_uppercase())
            .filter(|v| !v.is_empty()),
        leitweg_id: cfg.buyer.leitweg_id.filter(|v| !v.trim().is_empty()),
        electronic_address: cfg
            .buyer
            .email
            .filter(|v| !v.trim().is_empty())
            .map(ElectronicAddress::email),
        default_unit_price: Some(cfg.invoice.hourly_rate),
        default_tax_category: tax_category,
        default_vat_rate: cfg.invoice.vat_rate,
        default_payment_term_days: cfg.invoice.payment_term_days,
        archived_at: None,
    };

    let tx = db
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;

    let seller_id = insert_seller_tx(&tx, &seller_profile)?;

    let bank_account = BankAccount {
        id: 0,
        seller_id,
        bank_name: cfg.bank.bank_name,
        account_holder: cfg.bank.account_holder,
        iban: clean_iban,
        bic: cfg
            .bank
            .bic
            .map(|b| b.trim().to_uppercase())
            .filter(|b| !b.is_empty()),
        is_default: true,
    };
    let bank_account_id = insert_bank_tx(&tx, &bank_account)?;
    let client_id = insert_client_tx(&tx, &client)?;

    let layout_preset_id: i64 = match tx.query_row(
        "SELECT id FROM layout_presets WHERE is_default = 1 LIMIT 1",
        [],
        |row| row.get(0),
    ) {
        Ok(id) => id,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            insert_layout_preset_tx(&tx, &LayoutPreset::default())?
        }
        Err(e) => return Err(e.into()),
    };

    let template = InvoiceTemplate {
        id: 0,
        name: format!("Legacy Import: {buyer_name}"),
        seller_id,
        bank_account_id,
        client_id,
        layout_preset_id,
        output_mode: OutputMode::ZugferdEn16931,
        prefix: prefix.clone(),
        payment_term_days: cfg.invoice.payment_term_days,
        payment_term_text: cfg.invoice.payment_term_text,
        skonto: None,
        buyer_reference: None,
        lines: vec![TemplateLineItem {
            id: 0,
            sort_order: 0,
            name_template: line_template,
            description_template: None,
            quantity: Decimal::ONE,
            unit_code: "HUR".to_string(),
            net_unit_price: cfg.invoice.hourly_rate,
            base_quantity: Decimal::ONE,
            tax_category,
            vat_rate: cfg.invoice.vat_rate,
        }],
    };
    let template_id = insert_invoice_template_tx(&tx, &template)?;

    let now = Timestamp::now().to_string();
    let batch_job = BatchJob {
        id: 0,
        name: format!("Legacy Monthly: {buyer_name}"),
        template_id,
        enabled: true,
        schedule_kind: BatchScheduleKind::Monthly,
        schedule_expr: None,
        default_quantity: None,
        output_dir_override: cfg.invoice.output_directory,
        updated_at: now.clone(),
    };
    let batch_job_id = insert_batch_job_tx(&tx, &batch_job)?;

    let mut sequences_imported = 0usize;
    for (year_str, counter) in &state.years {
        let year: i32 = year_str.trim().parse().map_err(|_| {
            CoreError::LegacyImport(format!("invalid year key '{year_str}' in state.json"))
        })?;
        if *counter < 0 {
            return Err(CoreError::LegacyImport(format!(
                "negative counter {counter} for year '{year_str}' in state.json"
            )));
        }
        set_sequence_floor_tx(&tx, seller_id, &prefix, year, *counter)?;
        sequences_imported += 1;
    }

    let mut billed_months_imported = 0usize;
    for (month_key, invoice_num) in &state.months {
        tx.execute(
            "INSERT OR IGNORE INTO batch_runs (
                batch_job_id, period_key, invoice_id, status, error_message, started_at, finished_at
             ) VALUES (?1, ?2, NULL, 'succeeded', ?3, ?4, ?4)",
            params![
                batch_job_id,
                month_key.trim(),
                format!("Imported legacy invoice {invoice_num}"),
                now,
            ],
        )?;
        billed_months_imported += 1;
    }

    tx.commit()?;

    Ok(LegacyImportSummary {
        seller_id,
        bank_account_id,
        client_id,
        layout_preset_id,
        template_id,
        batch_job_id,
        sequences_imported,
        billed_months_imported,
    })
}
