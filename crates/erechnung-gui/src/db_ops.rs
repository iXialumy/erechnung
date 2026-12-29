//! GUI-side SQLite CRUD helpers complementing `erechnung_core::storage::Database`.
//!
//! All write helpers use `BEGIN IMMEDIATE` transactions (via `unchecked_transaction` or
//! `EXECUTE IMMEDIATE`) to uphold ADR 0002 concurrent GUI + CLI safety.

use std::collections::HashMap;

use erechnung_core::domain::money::{canonical_decimal_str, parse_decimal_str};
use erechnung_core::domain::{
    BankAccount, BatchJob, BatchRun, Client, InvoiceTemplate, LayoutPreset, OutputMode, SkontoTerm,
    TaxCategory, TemplateLineItem,
};
use erechnung_core::storage::Database;
use erechnung_core::{CoreError, CoreResult};
use jiff::Timestamp;
use rusqlite::{Connection, params};

fn with_immediate_tx<T>(
    conn: &Connection,
    f: impl FnOnce(&Connection) -> CoreResult<T>,
) -> CoreResult<T> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    match f(conn) {
        Ok(val) => {
            conn.execute_batch("COMMIT")?;
            Ok(val)
        }
        Err(err) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(err)
        }
    }
}

pub fn ensure_default_layout_preset(db: &mut Database) -> CoreResult<LayoutPreset> {
    let presets = db.list_layout_presets()?;
    if let Some(first) = presets.into_iter().next() {
        return Ok(first);
    }
    let mut default = LayoutPreset::default();
    let id = db.create_layout_preset(&default)?;
    default.id = id;
    Ok(default)
}

pub fn list_all_bank_accounts(db: &Database) -> CoreResult<Vec<BankAccount>> {
    let mut stmt = db.connection().prepare(
        "SELECT id, seller_id, bank_name, account_holder, iban, bic, is_default
         FROM bank_accounts ORDER BY seller_id ASC, is_default DESC, bank_name ASC",
    )?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(BankAccount {
            id: row.get(0)?,
            seller_id: row.get(1)?,
            bank_name: row.get(2)?,
            account_holder: row.get(3)?,
            iban: row.get(4)?,
            bic: row.get(5)?,
            is_default: row.get::<_, i64>(6)? != 0,
        });
    }
    Ok(out)
}

pub fn update_bank_account(db: &Database, account: &BankAccount) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        if account.is_default {
            conn.execute(
                "UPDATE bank_accounts SET is_default = 0 WHERE seller_id = ?1",
                [account.seller_id],
            )?;
        }
        let changed = conn.execute(
            "UPDATE bank_accounts SET
                seller_id = ?1, bank_name = ?2, account_holder = ?3,
                iban = ?4, bic = ?5, is_default = ?6
             WHERE id = ?7",
            params![
                account.seller_id,
                account.bank_name,
                account.account_holder,
                account.iban,
                account.bic,
                i64::from(account.is_default),
                account.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "BankAccount",
                id: account.id.to_string(),
            });
        }
        Ok(())
    })
}

pub fn update_client(db: &Database, client: &Client) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        let (ea_scheme, ea_value) = match &client.electronic_address {
            Some(ea) => (Some(ea.scheme_id.as_str()), Some(ea.value.as_str())),
            None => (None, None),
        };
        let changed = conn.execute(
            "UPDATE clients SET
                name = ?1, street = ?2, additional_line = ?3, postal_code = ?4,
                city = ?5, country_code = ?6, vat_id = ?7, leitweg_id = ?8,
                electronic_scheme_id = ?9, electronic_value = ?10,
                default_unit_price = ?11, default_tax_category = ?12,
                default_vat_rate = ?13, default_payment_term_days = ?14
             WHERE id = ?15",
            params![
                client.name,
                client.address.street,
                client.address.additional_line,
                client.address.postal_code,
                client.address.city,
                client.address.country_code,
                client.vat_id,
                client.leitweg_id,
                ea_scheme,
                ea_value,
                client.default_unit_price.map(canonical_decimal_str),
                client.default_tax_category.code(),
                canonical_decimal_str(client.default_vat_rate),
                i64::from(client.default_payment_term_days),
                client.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "Client",
                id: client.id.to_string(),
            });
        }
        Ok(())
    })
}

pub fn update_layout_preset(db: &Database, preset: &LayoutPreset) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        if preset.is_default {
            conn.execute("UPDATE layout_presets SET is_default = 0", [])?;
        }
        let changed = conn.execute(
            "UPDATE layout_presets SET
                name = ?1, is_default = ?2, template_version = ?3,
                margin_top_mm = ?4, margin_bottom_mm = ?5,
                margin_left_mm = ?6, margin_right_mm = ?7,
                font_family = ?8, font_size_pt = ?9, accent_color_hex = ?10,
                logo_path = ?11, header_text = ?12, footer_text = ?13,
                col_description_pct = ?14, col_quantity_pct = ?15,
                col_unit_price_pct = ?16, col_total_pct = ?17,
                letter_form = ?18, logo_max_height_mm = ?19,
                payment_note = ?20, show_fold_marks = ?21,
                font_regular_path = ?22, font_bold_path = ?23
             WHERE id = ?24",
            params![
                preset.name,
                i64::from(preset.is_default),
                preset.template_version,
                canonical_decimal_str(preset.margin_top_mm),
                canonical_decimal_str(preset.margin_bottom_mm),
                canonical_decimal_str(preset.margin_left_mm),
                canonical_decimal_str(preset.margin_right_mm),
                preset.font_family,
                canonical_decimal_str(preset.font_size_pt),
                preset.accent_color_hex,
                preset.logo_path,
                preset.header_text,
                preset.footer_text,
                i64::from(preset.col_description_pct),
                i64::from(preset.col_quantity_pct),
                i64::from(preset.col_unit_price_pct),
                i64::from(preset.col_total_pct),
                preset.letter_form.as_str(),
                canonical_decimal_str(preset.logo_max_height_mm),
                preset.payment_note,
                i64::from(preset.show_fold_marks),
                preset.font_regular_path,
                preset.font_bold_path,
                preset.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "LayoutPreset",
                id: preset.id.to_string(),
            });
        }
        Ok(())
    })
}

pub fn list_invoice_templates(db: &Database) -> CoreResult<Vec<InvoiceTemplate>> {
    let mut stmt = db.connection().prepare(
        "SELECT id, name, seller_id, bank_account_id, client_id, layout_preset_id,
                output_mode, prefix, payment_term_days, payment_term_text,
                skonto_days, skonto_percent, skonto_basis_amount, buyer_reference
         FROM invoice_templates ORDER BY name ASC",
    )?;
    let mut rows = stmt.query([])?;
    let mut templates = Vec::new();
    while let Some(row) = rows.next()? {
        let skonto = match (
            row.get::<_, Option<i64>>(10)?,
            row.get::<_, Option<String>>(11)?,
            row.get::<_, Option<String>>(12)?,
        ) {
            (Some(d), Some(p), b) => Some(SkontoTerm {
                days: d as u16,
                percent: parse_decimal_str(&p)?,
                basis_amount: b.map(|s| parse_decimal_str(&s)).transpose()?,
            }),
            _ => None,
        };
        templates.push(InvoiceTemplate {
            id: row.get(0)?,
            name: row.get(1)?,
            seller_id: row.get(2)?,
            bank_account_id: row.get(3)?,
            client_id: row.get(4)?,
            layout_preset_id: row.get(5)?,
            output_mode: OutputMode::parse(&row.get::<_, String>(6)?)?,
            prefix: row.get(7)?,
            payment_term_days: row.get::<_, i64>(8)? as u16,
            payment_term_text: row.get(9)?,
            skonto,
            buyer_reference: row.get(13)?,
            lines: Vec::new(),
        });
    }
    drop(rows);
    drop(stmt);

    let mut lstmt = db.connection().prepare(
        "SELECT id, sort_order, name_template, description_template, quantity, unit_code,
                net_unit_price, base_quantity, tax_category, vat_rate
         FROM invoice_template_lines WHERE template_id = ?1
         ORDER BY sort_order ASC, id ASC",
    )?;
    for tpl in &mut templates {
        let mut lrows = lstmt.query([tpl.id])?;
        while let Some(lrow) = lrows.next()? {
            tpl.lines.push(TemplateLineItem {
                id: lrow.get(0)?,
                sort_order: lrow.get(1)?,
                name_template: lrow.get(2)?,
                description_template: lrow.get(3)?,
                quantity: parse_decimal_str(&lrow.get::<_, String>(4)?)?,
                unit_code: lrow.get(5)?,
                net_unit_price: parse_decimal_str(&lrow.get::<_, String>(6)?)?,
                base_quantity: parse_decimal_str(&lrow.get::<_, String>(7)?)?,
                tax_category: TaxCategory::parse(&lrow.get::<_, String>(8)?)?,
                vat_rate: parse_decimal_str(&lrow.get::<_, String>(9)?)?,
            });
        }
    }
    Ok(templates)
}

pub fn update_invoice_template(db: &Database, template: &InvoiceTemplate) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        let (skonto_days, skonto_percent, skonto_basis) = match &template.skonto {
            Some(s) => (
                Some(i64::from(s.days)),
                Some(canonical_decimal_str(s.percent)),
                s.basis_amount.map(canonical_decimal_str),
            ),
            None => (None, None, None),
        };
        let changed = conn.execute(
            "UPDATE invoice_templates SET
                name = ?1, seller_id = ?2, bank_account_id = ?3, client_id = ?4,
                layout_preset_id = ?5, output_mode = ?6, prefix = ?7,
                payment_term_days = ?8, payment_term_text = ?9,
                skonto_days = ?10, skonto_percent = ?11, skonto_basis_amount = ?12,
                buyer_reference = ?13
             WHERE id = ?14",
            params![
                template.name,
                template.seller_id,
                template.bank_account_id,
                template.client_id,
                template.layout_preset_id,
                template.output_mode.as_str(),
                template.prefix,
                i64::from(template.payment_term_days),
                template.payment_term_text,
                skonto_days,
                skonto_percent,
                skonto_basis,
                template.buyer_reference,
                template.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "InvoiceTemplate",
                id: template.id.to_string(),
            });
        }
        conn.execute(
            "DELETE FROM invoice_template_lines WHERE template_id = ?1",
            [template.id],
        )?;
        for (idx, line) in template.lines.iter().enumerate() {
            conn.execute(
                "INSERT INTO invoice_template_lines (
                    template_id, sort_order, name_template, description_template,
                    quantity, unit_code, net_unit_price, base_quantity, tax_category, vat_rate
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    template.id,
                    idx as i32,
                    line.name_template,
                    line.description_template,
                    canonical_decimal_str(line.quantity),
                    line.unit_code,
                    canonical_decimal_str(line.net_unit_price),
                    canonical_decimal_str(line.base_quantity),
                    line.tax_category.code(),
                    canonical_decimal_str(line.vat_rate),
                ],
            )?;
        }
        Ok(())
    })
}

pub fn update_batch_job(db: &Database, job: &BatchJob) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        let now = Timestamp::now().to_string();
        let changed = conn.execute(
            "UPDATE batch_jobs SET
                name = ?1, template_id = ?2, enabled = ?3, schedule_kind = ?4,
                schedule_expr = ?5, default_quantity = ?6, output_dir_override = ?7,
                updated_at = ?8
             WHERE id = ?9",
            params![
                job.name,
                job.template_id,
                i64::from(job.enabled),
                job.schedule_kind.as_str(),
                job.schedule_expr,
                job.default_quantity.map(canonical_decimal_str),
                job.output_dir_override,
                now,
                job.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "BatchJob",
                id: job.id.to_string(),
            });
        }
        Ok(())
    })
}

pub fn set_batch_job_enabled(db: &Database, job_id: i64, enabled: bool) -> CoreResult<()> {
    with_immediate_tx(db.connection(), |conn| {
        let now = Timestamp::now().to_string();
        let changed = conn.execute(
            "UPDATE batch_jobs SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(enabled), now, job_id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "BatchJob",
                id: job_id.to_string(),
            });
        }
        Ok(())
    })
}

pub fn latest_batch_runs(db: &Database, jobs: &[BatchJob]) -> CoreResult<HashMap<i64, BatchRun>> {
    let mut map = HashMap::new();
    for job in jobs {
        if let Some(latest) = db.list_batch_runs(job.id)?.into_iter().next() {
            map.insert(job.id, latest);
        }
    }
    Ok(map)
}
