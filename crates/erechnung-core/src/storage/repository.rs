use jiff::{Timestamp, civil::Date};
use rusqlite::{OptionalExtension, Row, Transaction, TransactionBehavior, params};
use rust_decimal::Decimal;
use std::str::FromStr;

use crate::domain::calculation::calculate_invoice_totals;
use crate::domain::money::{canonical_decimal_str, parse_decimal_str};
use crate::domain::types::{
    AllowanceCharge, BankAccount, BatchJob, BatchRun, BatchRunStatus, BatchScheduleKind, Client,
    ElectronicAddress, Invoice, InvoiceNote, InvoiceSequence, InvoiceSnapshot, InvoiceStatus,
    InvoiceTemplate, LayoutPreset, LetterForm, LineItem, OutputMode, PostalAddress, SellerContact,
    SellerProfile, SkontoTerm, TaxCategory, TemplateLineItem, format_invoice_number,
};
use crate::domain::validation::validate_invoice;
use crate::error::{CoreError, CoreResult};
use crate::storage::db::Database;

/// Filter parameters for querying the invoice ledger.
#[derive(Debug, Clone, Default)]
pub struct InvoiceFilter {
    pub seller_id: Option<i64>,
    pub client_id: Option<i64>,
    pub status: Option<InvoiceStatus>,
    pub output_mode: Option<OutputMode>,
    pub issue_date_from: Option<Date>,
    pub issue_date_to: Option<Date>,
}

fn now_rfc3339() -> String {
    Timestamp::now().to_string()
}

fn parse_date(raw: &str) -> CoreResult<Date> {
    Date::from_str(raw).map_err(|e| CoreError::InvalidDate {
        value: raw.to_string(),
        reason: e.to_string(),
    })
}

fn parse_opt_date(raw: Option<String>) -> CoreResult<Option<Date>> {
    raw.map(|s| parse_date(&s)).transpose()
}

fn parse_opt_decimal(raw: Option<String>) -> CoreResult<Option<Decimal>> {
    raw.map(|s| parse_decimal_str(&s)).transpose()
}

fn format_opt_decimal(val: Option<Decimal>) -> Option<String> {
    val.map(canonical_decimal_str)
}

fn parse_skonto(
    days: Option<i64>,
    percent: Option<String>,
    basis: Option<String>,
) -> CoreResult<Option<SkontoTerm>> {
    match (days, percent) {
        (Some(d), Some(p)) => Ok(Some(SkontoTerm {
            days: d as u16,
            percent: parse_decimal_str(&p)?,
            basis_amount: parse_opt_decimal(basis)?,
        })),
        _ => Ok(None),
    }
}

fn row_to_seller(row: &Row<'_>) -> CoreResult<SellerProfile> {
    let contact = match (
        row.get::<_, Option<String>>(10)?,
        row.get::<_, Option<String>>(11)?,
        row.get::<_, Option<String>>(12)?,
    ) {
        (Some(name), Some(phone), Some(email)) => Some(SellerContact { name, phone, email }),
        _ => None,
    };

    let electronic_address = match (
        row.get::<_, Option<String>>(13)?,
        row.get::<_, Option<String>>(14)?,
    ) {
        (Some(scheme_id), Some(value)) => Some(ElectronicAddress { scheme_id, value }),
        _ => None,
    };

    Ok(SellerProfile {
        id: row.get(0)?,
        name: row.get(1)?,
        subtitle: row.get(2)?,
        address: PostalAddress {
            street: row.get(3)?,
            additional_line: row.get(4)?,
            postal_code: row.get(5)?,
            city: row.get(6)?,
            country_code: row.get(7)?,
        },
        vat_id: row.get(8)?,
        tax_number: row.get(9)?,
        contact,
        electronic_address,
        is_default: row.get::<_, i64>(15)? != 0,
    })
}

fn row_to_bank(row: &Row<'_>) -> CoreResult<BankAccount> {
    Ok(BankAccount {
        id: row.get(0)?,
        seller_id: row.get(1)?,
        bank_name: row.get(2)?,
        account_holder: row.get(3)?,
        iban: row.get(4)?,
        bic: row.get(5)?,
        is_default: row.get::<_, i64>(6)? != 0,
    })
}

fn row_to_client(row: &Row<'_>) -> CoreResult<Client> {
    let electronic_address = match (
        row.get::<_, Option<String>>(8)?,
        row.get::<_, Option<String>>(9)?,
    ) {
        (Some(scheme_id), Some(value)) => Some(ElectronicAddress { scheme_id, value }),
        _ => None,
    };

    Ok(Client {
        id: row.get(0)?,
        name: row.get(1)?,
        address: PostalAddress {
            street: row.get(2)?,
            additional_line: row.get(3)?,
            postal_code: row.get(4)?,
            city: row.get(5)?,
            country_code: row.get(6)?,
        },
        vat_id: row.get(7)?,
        leitweg_id: row.get(10)?,
        electronic_address,
        default_unit_price: parse_opt_decimal(row.get(11)?)?,
        default_tax_category: TaxCategory::parse(&row.get::<_, String>(12)?)?,
        default_vat_rate: parse_decimal_str(&row.get::<_, String>(13)?)?,
        default_payment_term_days: row.get::<_, i64>(14)? as u16,
        archived_at: row.get(15)?,
    })
}

fn row_to_layout_preset(row: &Row<'_>) -> CoreResult<LayoutPreset> {
    Ok(LayoutPreset {
        id: row.get(0)?,
        name: row.get(1)?,
        is_default: row.get::<_, i64>(2)? != 0,
        template_version: row.get(3)?,
        margin_top_mm: parse_decimal_str(&row.get::<_, String>(4)?)?,
        margin_bottom_mm: parse_decimal_str(&row.get::<_, String>(5)?)?,
        margin_left_mm: parse_decimal_str(&row.get::<_, String>(6)?)?,
        margin_right_mm: parse_decimal_str(&row.get::<_, String>(7)?)?,
        font_family: row.get(8)?,
        font_size_pt: parse_decimal_str(&row.get::<_, String>(9)?)?,
        accent_color_hex: row.get(10)?,
        logo_path: row.get(11)?,
        header_text: row.get(12)?,
        footer_text: row.get(13)?,
        col_description_pct: row.get::<_, i64>(14)? as u8,
        col_quantity_pct: row.get::<_, i64>(15)? as u8,
        col_unit_price_pct: row.get::<_, i64>(16)? as u8,
        col_total_pct: row.get::<_, i64>(17)? as u8,
        letter_form: LetterForm::parse(&row.get::<_, String>(18)?)?,
        logo_max_height_mm: parse_decimal_str(&row.get::<_, String>(19)?)?,
        payment_note: row.get(20)?,
        show_fold_marks: row.get::<_, i64>(21)? != 0,
        font_regular_path: row.get(22)?,
        font_bold_path: row.get(23)?,
    })
}

fn load_invoice_lines_tx(tx: &Transaction<'_>, invoice_id: i64) -> CoreResult<Vec<LineItem>> {
    let mut stmt = tx.prepare(
        "SELECT id, sort_order, line_id, name, description, quantity, unit_code,
                net_unit_price, base_quantity, tax_category, vat_rate,
                allowances_charges_json, service_period_start, service_period_end
         FROM invoice_line_items
         WHERE invoice_id = ?1
         ORDER BY sort_order ASC, id ASC",
    )?;
    let mut rows = stmt.query([invoice_id])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let ac_json: String = row.get(11)?;
        let allowances_charges: Vec<AllowanceCharge> = serde_json::from_str(&ac_json)?;
        items.push(LineItem {
            id: row.get(0)?,
            sort_order: row.get(1)?,
            line_id: row.get(2)?,
            name: row.get(3)?,
            description: row.get(4)?,
            quantity: parse_decimal_str(&row.get::<_, String>(5)?)?,
            unit_code: row.get(6)?,
            net_unit_price: parse_decimal_str(&row.get::<_, String>(7)?)?,
            base_quantity: parse_decimal_str(&row.get::<_, String>(8)?)?,
            tax_category: TaxCategory::parse(&row.get::<_, String>(9)?)?,
            vat_rate: parse_decimal_str(&row.get::<_, String>(10)?)?,
            allowances_charges,
            service_period_start: parse_opt_date(row.get(12)?)?,
            service_period_end: parse_opt_date(row.get(13)?)?,
        });
    }
    Ok(items)
}

fn load_invoice_tx(tx: &Transaction<'_>, invoice_id: i64) -> CoreResult<Invoice> {
    let mut stmt = tx.prepare(
        "SELECT id, seller_id, bank_account_id, client_id, layout_preset_id, output_mode,
                status, prefix, invoice_number, type_code, currency_code, issue_date, due_date,
                service_period_start, service_period_end, buyer_reference, buyer_order_reference,
                contract_reference, payment_term_days, payment_term_text, skonto_days,
                skonto_percent, skonto_basis_amount, prepaid_minor, notes_json,
                doc_allowances_charges_json, net_minor, vat_minor, gross_minor,
                due_payable_minor, output_path, sha256, template_version, created_at, finalized_at
         FROM invoices WHERE id = ?1",
    )?;
    let mut rows = stmt.query([invoice_id])?;
    let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
        entity: "Invoice",
        id: invoice_id.to_string(),
    })?;

    let notes_json: String = row.get(24)?;
    let doc_ac_json: String = row.get(25)?;
    let notes: Vec<InvoiceNote> = serde_json::from_str(&notes_json)?;
    let document_allowances_charges: Vec<AllowanceCharge> = serde_json::from_str(&doc_ac_json)?;

    let mut invoice = Invoice {
        id: row.get(0)?,
        seller_id: row.get(1)?,
        bank_account_id: row.get(2)?,
        client_id: row.get(3)?,
        layout_preset_id: row.get(4)?,
        output_mode: OutputMode::parse(&row.get::<_, String>(5)?)?,
        status: InvoiceStatus::parse(&row.get::<_, String>(6)?)?,
        prefix: row.get(7)?,
        invoice_number: row.get(8)?,
        type_code: row.get(9)?,
        currency_code: row.get(10)?,
        issue_date: parse_date(&row.get::<_, String>(11)?)?,
        due_date: parse_date(&row.get::<_, String>(12)?)?,
        service_period_start: parse_opt_date(row.get(13)?)?,
        service_period_end: parse_opt_date(row.get(14)?)?,
        buyer_reference: row.get(15)?,
        buyer_order_reference: row.get(16)?,
        contract_reference: row.get(17)?,
        payment_term_days: row.get::<_, i64>(18)? as u16,
        payment_term_text: row.get(19)?,
        skonto: parse_skonto(row.get(20)?, row.get(21)?, row.get(22)?)?,
        prepaid_minor: row.get(23)?,
        notes,
        line_items: Vec::new(),
        document_allowances_charges,
        net_minor: row.get(26)?,
        vat_minor: row.get(27)?,
        gross_minor: row.get(28)?,
        due_payable_minor: row.get(29)?,
        output_path: row.get(30)?,
        sha256: row.get(31)?,
        template_version: row.get(32)?,
        created_at: row.get(33)?,
        finalized_at: row.get(34)?,
    };
    drop(rows);
    drop(stmt);

    invoice.line_items = load_invoice_lines_tx(tx, invoice_id)?;
    Ok(invoice)
}

fn allocate_next_number_tx(
    tx: &Transaction<'_>,
    seller_id: i64,
    prefix: &str,
    year: i32,
) -> CoreResult<i64> {
    let next_num: i64 = tx.query_row(
        "INSERT INTO invoice_sequences (seller_id, prefix, year, last_number)
         VALUES (?1, ?2, ?3, 1)
         ON CONFLICT (seller_id, prefix, year)
         DO UPDATE SET last_number = last_number + 1
         RETURNING last_number",
        params![seller_id, prefix.trim(), year],
        |row| row.get(0),
    )?;
    Ok(next_num)
}

impl Database {
    // --- App Settings ---

    pub fn get_setting(&self, key: &str) -> CoreResult<Option<String>> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO app_settings (key, value, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now_rfc3339()],
        )?;
        tx.commit()?;
        Ok(())
    }

    // --- SellerProfile ---

    pub fn create_seller_profile(&mut self, profile: &SellerProfile) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_seller_tx(&tx, profile)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn get_seller_profile(&self, id: i64) -> CoreResult<SellerProfile> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, subtitle, street, additional_line, postal_code, city, country_code,
                    vat_id, tax_number, contact_name, contact_phone, contact_email,
                    electronic_scheme_id, electronic_value, is_default
             FROM seller_profiles WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
            entity: "SellerProfile",
            id: id.to_string(),
        })?;
        row_to_seller(row)
    }

    pub fn list_seller_profiles(&self) -> CoreResult<Vec<SellerProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, subtitle, street, additional_line, postal_code, city, country_code,
                    vat_id, tax_number, contact_name, contact_phone, contact_email,
                    electronic_scheme_id, electronic_value, is_default
             FROM seller_profiles ORDER BY is_default DESC, name ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(row_to_seller(row)?);
        }
        Ok(out)
    }

    pub fn update_seller_profile(&mut self, profile: &SellerProfile) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (c_name, c_phone, c_email) = match &profile.contact {
            Some(c) => (
                Some(c.name.as_str()),
                Some(c.phone.as_str()),
                Some(c.email.as_str()),
            ),
            None => (None, None, None),
        };
        let (e_scheme, e_val) = match &profile.electronic_address {
            Some(e) => (Some(e.scheme_id.as_str()), Some(e.value.as_str())),
            None => (None, None),
        };
        let changed = tx.execute(
            "UPDATE seller_profiles SET
                name = ?1, subtitle = ?2, street = ?3, additional_line = ?4,
                postal_code = ?5, city = ?6, country_code = ?7, vat_id = ?8,
                tax_number = ?9, contact_name = ?10, contact_phone = ?11,
                contact_email = ?12, electronic_scheme_id = ?13, electronic_value = ?14,
                is_default = ?15
             WHERE id = ?16",
            params![
                profile.name,
                profile.subtitle,
                profile.address.street,
                profile.address.additional_line,
                profile.address.postal_code,
                profile.address.city,
                profile.address.country_code,
                profile.vat_id,
                profile.tax_number,
                c_name,
                c_phone,
                c_email,
                e_scheme,
                e_val,
                i64::from(profile.is_default),
                profile.id,
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "SellerProfile",
                id: profile.id.to_string(),
            });
        }
        tx.commit()?;
        Ok(())
    }

    // --- BankAccount ---

    pub fn create_bank_account(&mut self, account: &BankAccount) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_bank_tx(&tx, account)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn get_bank_account(&self, id: i64) -> CoreResult<BankAccount> {
        let mut stmt = self.conn.prepare(
            "SELECT id, seller_id, bank_name, account_holder, iban, bic, is_default
             FROM bank_accounts WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
            entity: "BankAccount",
            id: id.to_string(),
        })?;
        row_to_bank(row)
    }

    pub fn list_bank_accounts_for_seller(&self, seller_id: i64) -> CoreResult<Vec<BankAccount>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, seller_id, bank_name, account_holder, iban, bic, is_default
             FROM bank_accounts WHERE seller_id = ?1 ORDER BY is_default DESC, id ASC",
        )?;
        let mut rows = stmt.query([seller_id])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(row_to_bank(row)?);
        }
        Ok(out)
    }

    // --- Client ---

    pub fn create_client(&mut self, client: &Client) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_client_tx(&tx, client)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn get_client(&self, id: i64) -> CoreResult<Client> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, street, additional_line, postal_code, city, country_code,
                    vat_id, electronic_scheme_id, electronic_value, leitweg_id,
                    default_unit_price, default_tax_category, default_vat_rate,
                    default_payment_term_days, archived_at
             FROM clients WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
            entity: "Client",
            id: id.to_string(),
        })?;
        row_to_client(row)
    }

    pub fn list_clients(&self, include_archived: bool) -> CoreResult<Vec<Client>> {
        let sql = if include_archived {
            "SELECT id, name, street, additional_line, postal_code, city, country_code,
                    vat_id, electronic_scheme_id, electronic_value, leitweg_id,
                    default_unit_price, default_tax_category, default_vat_rate,
                    default_payment_term_days, archived_at
             FROM clients ORDER BY name ASC"
        } else {
            "SELECT id, name, street, additional_line, postal_code, city, country_code,
                    vat_id, electronic_scheme_id, electronic_value, leitweg_id,
                    default_unit_price, default_tax_category, default_vat_rate,
                    default_payment_term_days, archived_at
             FROM clients WHERE archived_at IS NULL ORDER BY name ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(row_to_client(row)?);
        }
        Ok(out)
    }

    pub fn archive_client(&mut self, id: i64) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE clients SET archived_at = ?1 WHERE id = ?2",
            params![now_rfc3339(), id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "Client",
                id: id.to_string(),
            });
        }
        tx.commit()?;
        Ok(())
    }

    // --- LayoutPreset ---

    pub fn create_layout_preset(&mut self, preset: &LayoutPreset) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_layout_preset_tx(&tx, preset)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn get_layout_preset(&self, id: i64) -> CoreResult<LayoutPreset> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, is_default, template_version, margin_top_mm, margin_bottom_mm,
                    margin_left_mm, margin_right_mm, font_family, font_size_pt, accent_color_hex,
                    logo_path, header_text, footer_text, col_description_pct, col_quantity_pct,
                    col_unit_price_pct, col_total_pct, letter_form, logo_max_height_mm,
                    payment_note, show_fold_marks, font_regular_path, font_bold_path
             FROM layout_presets WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
            entity: "LayoutPreset",
            id: id.to_string(),
        })?;
        row_to_layout_preset(row)
    }

    pub fn list_layout_presets(&self) -> CoreResult<Vec<LayoutPreset>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, is_default, template_version, margin_top_mm, margin_bottom_mm,
                    margin_left_mm, margin_right_mm, font_family, font_size_pt, accent_color_hex,
                    logo_path, header_text, footer_text, col_description_pct, col_quantity_pct,
                    col_unit_price_pct, col_total_pct, letter_form, logo_max_height_mm,
                    payment_note, show_fold_marks, font_regular_path, font_bold_path
             FROM layout_presets ORDER BY is_default DESC, name ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(row_to_layout_preset(row)?);
        }
        Ok(out)
    }

    // --- InvoiceTemplate ---

    pub fn create_invoice_template(&mut self, template: &InvoiceTemplate) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_invoice_template_tx(&tx, template)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn get_invoice_template(&self, id: i64) -> CoreResult<InvoiceTemplate> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, seller_id, bank_account_id, client_id, layout_preset_id,
                    output_mode, prefix, payment_term_days, payment_term_text,
                    skonto_days, skonto_percent, skonto_basis_amount, buyer_reference
             FROM invoice_templates WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
            entity: "InvoiceTemplate",
            id: id.to_string(),
        })?;
        let mut tpl = InvoiceTemplate {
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
            skonto: parse_skonto(row.get(10)?, row.get(11)?, row.get(12)?)?,
            buyer_reference: row.get(13)?,
            lines: Vec::new(),
        };
        drop(rows);
        drop(stmt);

        let mut lstmt = self.conn.prepare(
            "SELECT id, sort_order, name_template, description_template, quantity, unit_code,
                    net_unit_price, base_quantity, tax_category, vat_rate
             FROM invoice_template_lines WHERE template_id = ?1
             ORDER BY sort_order ASC, id ASC",
        )?;
        let mut lrows = lstmt.query([id])?;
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
        Ok(tpl)
    }

    // --- InvoiceSequence ---

    /// Atomically increment and return the next sequence number for `(seller_id, prefix, year)`.
    pub fn allocate_next_invoice_number(
        &mut self,
        seller_id: i64,
        prefix: &str,
        year: i32,
    ) -> CoreResult<(i64, String)> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let counter = allocate_next_number_tx(&tx, seller_id, prefix, year)?;
        tx.commit()?;
        let formatted = format_invoice_number(prefix, year, counter);
        Ok((counter, formatted))
    }

    pub fn get_invoice_sequence(
        &self,
        seller_id: i64,
        prefix: &str,
        year: i32,
    ) -> CoreResult<Option<InvoiceSequence>> {
        let mut stmt = self.conn.prepare(
            "SELECT seller_id, prefix, year, last_number
             FROM invoice_sequences
             WHERE seller_id = ?1 AND prefix = ?2 AND year = ?3",
        )?;
        let mut rows = stmt.query(params![seller_id, prefix.trim(), year])?;
        match rows.next()? {
            Some(row) => Ok(Some(InvoiceSequence {
                seller_id: row.get(0)?,
                prefix: row.get(1)?,
                year: row.get(2)?,
                last_number: row.get(3)?,
            })),
            None => Ok(None),
        }
    }

    /// Ensure the sequence counter is at least `min_last_number` (used by legacy importer).
    pub fn set_sequence_floor(
        &mut self,
        seller_id: i64,
        prefix: &str,
        year: i32,
        min_last_number: i64,
    ) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        set_sequence_floor_tx(&tx, seller_id, prefix, year, min_last_number)?;
        tx.commit()?;
        Ok(())
    }

    // --- Invoice (Draft -> Finalized + InvoiceSnapshot) ---

    pub fn create_draft_invoice(&mut self, invoice: &Invoice) -> CoreResult<i64> {
        if invoice.status != InvoiceStatus::Draft {
            return Err(CoreError::InvalidState(
                "create_draft_invoice requires InvoiceStatus::Draft".to_string(),
            ));
        }
        let totals = calculate_invoice_totals(
            &invoice.line_items,
            &invoice.document_allowances_charges,
            invoice.prepaid_minor,
        )?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let notes_json = serde_json::to_string(&invoice.notes)?;
        let doc_ac_json = serde_json::to_string(&invoice.document_allowances_charges)?;
        let (sk_days, sk_pct, sk_basis) = match &invoice.skonto {
            Some(s) => (
                Some(i64::from(s.days)),
                Some(canonical_decimal_str(s.percent)),
                format_opt_decimal(s.basis_amount),
            ),
            None => (None, None, None),
        };
        let created_at = if invoice.created_at.is_empty() {
            now_rfc3339()
        } else {
            invoice.created_at.clone()
        };

        tx.execute(
            "INSERT INTO invoices (
                seller_id, bank_account_id, client_id, layout_preset_id, output_mode, status,
                prefix, invoice_number, type_code, currency_code, issue_date, due_date,
                service_period_start, service_period_end, buyer_reference, buyer_order_reference,
                contract_reference, payment_term_days, payment_term_text, skonto_days,
                skonto_percent, skonto_basis_amount, prepaid_minor, notes_json,
                doc_allowances_charges_json, net_minor, vat_minor, gross_minor,
                due_payable_minor, output_path, sha256, template_version, created_at, finalized_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, 'draft',
                ?6, ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19,
                ?20, ?21, ?22, ?23,
                ?24, ?25, ?26, ?27,
                ?28, ?29, ?30, ?31, ?32, NULL
             )",
            params![
                invoice.seller_id,
                invoice.bank_account_id,
                invoice.client_id,
                invoice.layout_preset_id,
                invoice.output_mode.as_str(),
                invoice.prefix,
                invoice.invoice_number,
                invoice.type_code,
                invoice.currency_code,
                invoice.issue_date.to_string(),
                invoice.due_date.to_string(),
                invoice.service_period_start.map(|d| d.to_string()),
                invoice.service_period_end.map(|d| d.to_string()),
                invoice.buyer_reference,
                invoice.buyer_order_reference,
                invoice.contract_reference,
                i64::from(invoice.payment_term_days),
                invoice.payment_term_text,
                sk_days,
                sk_pct,
                sk_basis,
                invoice.prepaid_minor,
                notes_json,
                doc_ac_json,
                totals.net_minor,
                totals.vat_minor,
                totals.gross_minor,
                totals.due_payable_minor,
                invoice.output_path,
                invoice.sha256,
                invoice.template_version,
                created_at,
            ],
        )?;
        let invoice_id = tx.last_insert_rowid();

        for (line, computed) in invoice.line_items.iter().zip(totals.lines.iter()) {
            let ac_json = serde_json::to_string(&line.allowances_charges)?;
            tx.execute(
                "INSERT INTO invoice_line_items (
                    invoice_id, sort_order, line_id, name, description, quantity, unit_code,
                    net_unit_price, base_quantity, tax_category, vat_rate,
                    allowances_charges_json, service_period_start, service_period_end,
                    line_net_minor
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    invoice_id,
                    line.sort_order,
                    line.line_id,
                    line.name,
                    line.description,
                    canonical_decimal_str(line.quantity),
                    line.unit_code,
                    canonical_decimal_str(line.net_unit_price),
                    canonical_decimal_str(line.base_quantity),
                    line.tax_category.code(),
                    canonical_decimal_str(line.vat_rate),
                    ac_json,
                    line.service_period_start.map(|d| d.to_string()),
                    line.service_period_end.map(|d| d.to_string()),
                    computed.line_net_minor,
                ],
            )?;
        }

        tx.commit()?;
        Ok(invoice_id)
    }

    pub fn get_invoice(&mut self, invoice_id: i64) -> CoreResult<Invoice> {
        let tx = self.conn.transaction()?;
        load_invoice_tx(&tx, invoice_id)
    }

    pub fn list_invoices(&mut self, filter: &InvoiceFilter) -> CoreResult<Vec<Invoice>> {
        let mut sql = String::from("SELECT id FROM invoices WHERE 1=1");
        let mut conditions: Vec<String> = Vec::new();
        if let Some(seller_id) = filter.seller_id {
            conditions.push(format!("seller_id = {seller_id}"));
        }
        if let Some(client_id) = filter.client_id {
            conditions.push(format!("client_id = {client_id}"));
        }
        if let Some(status) = filter.status {
            conditions.push(format!("status = '{}'", status.as_str()));
        }
        if let Some(mode) = filter.output_mode {
            conditions.push(format!("output_mode = '{}'", mode.as_str()));
        }
        if let Some(from) = filter.issue_date_from {
            conditions.push(format!("issue_date >= '{from}'"));
        }
        if let Some(to) = filter.issue_date_to {
            conditions.push(format!("issue_date <= '{to}'"));
        }
        for c in conditions {
            sql.push_str(" AND ");
            sql.push_str(&c);
        }
        sql.push_str(" ORDER BY issue_date DESC, id DESC");

        let tx = self.conn.transaction()?;
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare(&sql)?;
            let mut rows = stmt.query([])?;
            let mut acc = Vec::new();
            while let Some(row) = rows.next()? {
                acc.push(row.get(0)?);
            }
            acc
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(load_invoice_tx(&tx, id)?);
        }
        Ok(out)
    }

    /// Atomically validate, number, compute totals, capture an immutable `InvoiceSnapshot`,
    /// and transition an invoice from `Draft` to `Finalized` inside a single `BEGIN IMMEDIATE` transaction.
    ///
    /// If validation fails, no sequence number is burned.
    pub fn finalize_invoice(
        &mut self,
        invoice_id: i64,
        output_path: Option<&str>,
        sha256: Option<&str>,
    ) -> CoreResult<(Invoice, InvoiceSnapshot)> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let mut invoice = load_invoice_tx(&tx, invoice_id)?;
        if invoice.status != InvoiceStatus::Draft {
            return Err(CoreError::InvalidState(format!(
                "Invoice {invoice_id} is already finalized"
            )));
        }

        let seller = {
            let mut stmt = tx.prepare(
                "SELECT id, name, subtitle, street, additional_line, postal_code, city, country_code,
                        vat_id, tax_number, contact_name, contact_phone, contact_email,
                        electronic_scheme_id, electronic_value, is_default
                 FROM seller_profiles WHERE id = ?1",
            )?;
            let mut rows = stmt.query([invoice.seller_id])?;
            let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
                entity: "SellerProfile",
                id: invoice.seller_id.to_string(),
            })?;
            row_to_seller(row)?
        };

        let bank = {
            let mut stmt = tx.prepare(
                "SELECT id, seller_id, bank_name, account_holder, iban, bic, is_default
                 FROM bank_accounts WHERE id = ?1",
            )?;
            let mut rows = stmt.query([invoice.bank_account_id])?;
            let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
                entity: "BankAccount",
                id: invoice.bank_account_id.to_string(),
            })?;
            row_to_bank(row)?
        };

        let client = {
            let mut stmt = tx.prepare(
                "SELECT id, name, street, additional_line, postal_code, city, country_code,
                        vat_id, electronic_scheme_id, electronic_value, leitweg_id,
                        default_unit_price, default_tax_category, default_vat_rate,
                        default_payment_term_days, archived_at
                 FROM clients WHERE id = ?1",
            )?;
            let mut rows = stmt.query([invoice.client_id])?;
            let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
                entity: "Client",
                id: invoice.client_id.to_string(),
            })?;
            row_to_client(row)?
        };

        let layout = {
            let mut stmt = tx.prepare(
                "SELECT id, name, is_default, template_version, margin_top_mm, margin_bottom_mm,
                        margin_left_mm, margin_right_mm, font_family, font_size_pt, accent_color_hex,
                        logo_path, header_text, footer_text, col_description_pct, col_quantity_pct,
                        col_unit_price_pct, col_total_pct, letter_form, logo_max_height_mm,
                    payment_note, show_fold_marks, font_regular_path, font_bold_path
                 FROM layout_presets WHERE id = ?1",
            )?;
            let mut rows = stmt.query([invoice.layout_preset_id])?;
            let row = rows.next()?.ok_or_else(|| CoreError::NotFound {
                entity: "LayoutPreset",
                id: invoice.layout_preset_id.to_string(),
            })?;
            row_to_layout_preset(row)?
        };

        let report = validate_invoice(&invoice, &seller, &bank, &client);
        if !report.is_valid() {
            return Err(CoreError::ValidationFailed(report));
        }

        let totals = calculate_invoice_totals(
            &invoice.line_items,
            &invoice.document_allowances_charges,
            invoice.prepaid_minor,
        )?;

        let invoice_number = match &invoice.invoice_number {
            Some(existing) if !existing.trim().is_empty() => existing.clone(),
            _ => {
                let year = i32::from(invoice.issue_date.year());
                let seq = allocate_next_number_tx(&tx, invoice.seller_id, &invoice.prefix, year)?;
                format_invoice_number(&invoice.prefix, year, seq)
            }
        };

        let finalized_at = now_rfc3339();
        let template_version = layout.template_version.clone();

        tx.execute(
            "UPDATE invoices SET
                status = 'finalized',
                invoice_number = ?1,
                net_minor = ?2,
                vat_minor = ?3,
                gross_minor = ?4,
                due_payable_minor = ?5,
                output_path = COALESCE(?6, output_path),
                sha256 = COALESCE(?7, sha256),
                template_version = ?8,
                finalized_at = ?9
             WHERE id = ?10",
            params![
                invoice_number,
                totals.net_minor,
                totals.vat_minor,
                totals.gross_minor,
                totals.due_payable_minor,
                output_path,
                sha256,
                template_version,
                finalized_at,
                invoice_id,
            ],
        )?;

        for (line, computed) in invoice.line_items.iter().zip(totals.lines.iter()) {
            tx.execute(
                "UPDATE invoice_line_items SET line_net_minor = ?1 WHERE id = ?2",
                params![computed.line_net_minor, line.id],
            )?;
        }

        let snapshot = InvoiceSnapshot {
            invoice_id,
            seller,
            bank_account: bank,
            client,
            layout_preset: layout,
            line_items: invoice.line_items.clone(),
            document_allowances_charges: invoice.document_allowances_charges.clone(),
            notes: invoice.notes.clone(),
            skonto: invoice.skonto.clone(),
            template_version: template_version.clone(),
            captured_at: finalized_at.clone(),
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        tx.execute(
            "INSERT INTO invoice_snapshots (invoice_id, snapshot_json, template_version, captured_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![invoice_id, snapshot_json, template_version, finalized_at],
        )?;

        invoice.status = InvoiceStatus::Finalized;
        invoice.invoice_number = Some(invoice_number);
        invoice.net_minor = totals.net_minor;
        invoice.vat_minor = totals.vat_minor;
        invoice.gross_minor = totals.gross_minor;
        invoice.due_payable_minor = totals.due_payable_minor;
        if let Some(p) = output_path {
            invoice.output_path = Some(p.to_string());
        }
        if let Some(h) = sha256 {
            invoice.sha256 = Some(h.to_string());
        }
        invoice.template_version = template_version;
        invoice.finalized_at = Some(finalized_at);

        tx.commit()?;
        Ok((invoice, snapshot))
    }

    pub fn get_invoice_snapshot(&self, invoice_id: i64) -> CoreResult<InvoiceSnapshot> {
        let json: String = self
            .conn
            .query_row(
                "SELECT snapshot_json FROM invoice_snapshots WHERE invoice_id = ?1",
                [invoice_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound {
                entity: "InvoiceSnapshot",
                id: invoice_id.to_string(),
            })?;
        let snapshot: InvoiceSnapshot = serde_json::from_str(&json)?;
        Ok(snapshot)
    }

    /// Record or update the emitted artifact `output_path` and `sha256` after rendering finishes
    /// (keeping rendering outside any open SQLite write transaction).
    pub fn set_invoice_output(
        &mut self,
        invoice_id: i64,
        output_path: &str,
        sha256: &str,
    ) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE invoices SET output_path = ?1, sha256 = ?2 WHERE id = ?3",
            params![output_path, sha256, invoice_id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "Invoice",
                id: invoice_id.to_string(),
            });
        }
        tx.commit()?;
        Ok(())
    }

    // --- BatchJob & BatchRun ---

    pub fn create_batch_job(&mut self, job: &BatchJob) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = insert_batch_job_tx(&tx, job)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn list_batch_jobs(&self) -> CoreResult<Vec<BatchJob>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, template_id, enabled, schedule_kind, schedule_expr,
                    default_quantity, output_dir_override, updated_at
             FROM batch_jobs ORDER BY name ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(BatchJob {
                id: row.get(0)?,
                name: row.get(1)?,
                template_id: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
                schedule_kind: BatchScheduleKind::parse(&row.get::<_, String>(4)?)?,
                schedule_expr: row.get(5)?,
                default_quantity: parse_opt_decimal(row.get(6)?)?,
                output_dir_override: row.get(7)?,
                updated_at: row.get(8)?,
            });
        }
        Ok(out)
    }

    /// Start a `BatchRun` for `(batch_job_id, period_key)`, enforcing per-period idempotency
    /// unless `force == true`.
    pub fn start_batch_run(
        &mut self,
        batch_job_id: i64,
        period_key: &str,
        force: bool,
    ) -> CoreResult<i64> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM batch_runs WHERE batch_job_id = ?1 AND period_key = ?2",
                params![batch_job_id, period_key],
                |row| row.get(0),
            )
            .optional()?;

        let run_id = match (existing, force) {
            (Some(_), false) => {
                return Err(CoreError::BatchPeriodAlreadyRun {
                    batch_job_id,
                    period_key: period_key.to_string(),
                });
            }
            (Some(id), true) => {
                tx.execute(
                    "UPDATE batch_runs SET invoice_id = NULL, status = 'running',
                        error_message = NULL, started_at = ?1, finished_at = NULL
                     WHERE id = ?2",
                    params![now_rfc3339(), id],
                )?;
                id
            }
            (None, _) => {
                tx.execute(
                    "INSERT INTO batch_runs (batch_job_id, period_key, status, started_at)
                     VALUES (?1, ?2, 'running', ?3)",
                    params![batch_job_id, period_key, now_rfc3339()],
                )?;
                tx.last_insert_rowid()
            }
        };

        tx.commit()?;
        Ok(run_id)
    }

    pub fn complete_batch_run(
        &mut self,
        run_id: i64,
        invoice_id: Option<i64>,
        status: BatchRunStatus,
        error_message: Option<&str>,
    ) -> CoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE batch_runs SET invoice_id = ?1, status = ?2, error_message = ?3, finished_at = ?4
             WHERE id = ?5",
            params![invoice_id, status.as_str(), error_message, now_rfc3339(), run_id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound {
                entity: "BatchRun",
                id: run_id.to_string(),
            });
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_batch_runs(&self, batch_job_id: i64) -> CoreResult<Vec<BatchRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, batch_job_id, period_key, invoice_id, status, error_message, started_at, finished_at
             FROM batch_runs WHERE batch_job_id = ?1 ORDER BY started_at DESC, id DESC",
        )?;
        let mut rows = stmt.query([batch_job_id])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(BatchRun {
                id: row.get(0)?,
                batch_job_id: row.get(1)?,
                period_key: row.get(2)?,
                invoice_id: row.get(3)?,
                status: BatchRunStatus::parse(&row.get::<_, String>(4)?)?,
                error_message: row.get(5)?,
                started_at: row.get(6)?,
                finished_at: row.get(7)?,
            });
        }
        Ok(out)
    }
}

// --- Internal transactional helpers shared with legacy_import ---

pub(crate) fn insert_seller_tx(tx: &Transaction<'_>, profile: &SellerProfile) -> CoreResult<i64> {
    let (c_name, c_phone, c_email) = match &profile.contact {
        Some(c) => (
            Some(c.name.as_str()),
            Some(c.phone.as_str()),
            Some(c.email.as_str()),
        ),
        None => (None, None, None),
    };
    let (e_scheme, e_val) = match &profile.electronic_address {
        Some(e) => (Some(e.scheme_id.as_str()), Some(e.value.as_str())),
        None => (None, None),
    };
    tx.execute(
        "INSERT INTO seller_profiles (
            name, subtitle, street, additional_line, postal_code, city, country_code,
            vat_id, tax_number, contact_name, contact_phone, contact_email,
            electronic_scheme_id, electronic_value, is_default
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            profile.name,
            profile.subtitle,
            profile.address.street,
            profile.address.additional_line,
            profile.address.postal_code,
            profile.address.city,
            profile.address.country_code,
            profile.vat_id,
            profile.tax_number,
            c_name,
            c_phone,
            c_email,
            e_scheme,
            e_val,
            i64::from(profile.is_default),
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn insert_bank_tx(tx: &Transaction<'_>, account: &BankAccount) -> CoreResult<i64> {
    tx.execute(
        "INSERT INTO bank_accounts (seller_id, bank_name, account_holder, iban, bic, is_default)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            account.seller_id,
            account.bank_name,
            account.account_holder,
            account.iban,
            account.bic,
            i64::from(account.is_default),
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn insert_client_tx(tx: &Transaction<'_>, client: &Client) -> CoreResult<i64> {
    let (e_scheme, e_val) = match &client.electronic_address {
        Some(e) => (Some(e.scheme_id.as_str()), Some(e.value.as_str())),
        None => (None, None),
    };
    tx.execute(
        "INSERT INTO clients (
            name, street, additional_line, postal_code, city, country_code,
            vat_id, leitweg_id, electronic_scheme_id, electronic_value,
            default_unit_price, default_tax_category, default_vat_rate,
            default_payment_term_days, archived_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            client.name,
            client.address.street,
            client.address.additional_line,
            client.address.postal_code,
            client.address.city,
            client.address.country_code,
            client.vat_id,
            client.leitweg_id,
            e_scheme,
            e_val,
            format_opt_decimal(client.default_unit_price),
            client.default_tax_category.code(),
            canonical_decimal_str(client.default_vat_rate),
            i64::from(client.default_payment_term_days),
            client.archived_at,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn insert_layout_preset_tx(
    tx: &Transaction<'_>,
    preset: &LayoutPreset,
) -> CoreResult<i64> {
    tx.execute(
        "INSERT INTO layout_presets (
            name, is_default, template_version, margin_top_mm, margin_bottom_mm,
            margin_left_mm, margin_right_mm, font_family, font_size_pt, accent_color_hex,
            logo_path, header_text, footer_text, col_description_pct, col_quantity_pct,
            col_unit_price_pct, col_total_pct, letter_form, logo_max_height_mm,
            payment_note, show_fold_marks, font_regular_path, font_bold_path
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                   ?18, ?19, ?20, ?21, ?22, ?23)",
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
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn insert_invoice_template_tx(
    tx: &Transaction<'_>,
    template: &InvoiceTemplate,
) -> CoreResult<i64> {
    let (sk_days, sk_pct, sk_basis) = match &template.skonto {
        Some(s) => (
            Some(i64::from(s.days)),
            Some(canonical_decimal_str(s.percent)),
            format_opt_decimal(s.basis_amount),
        ),
        None => (None, None, None),
    };
    tx.execute(
        "INSERT INTO invoice_templates (
            name, seller_id, bank_account_id, client_id, layout_preset_id,
            output_mode, prefix, payment_term_days, payment_term_text,
            skonto_days, skonto_percent, skonto_basis_amount, buyer_reference
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
            sk_days,
            sk_pct,
            sk_basis,
            template.buyer_reference,
        ],
    )?;
    let template_id = tx.last_insert_rowid();

    for line in &template.lines {
        tx.execute(
            "INSERT INTO invoice_template_lines (
                template_id, sort_order, name_template, description_template,
                quantity, unit_code, net_unit_price, base_quantity, tax_category, vat_rate
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                template_id,
                line.sort_order,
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

    Ok(template_id)
}

pub(crate) fn insert_batch_job_tx(tx: &Transaction<'_>, job: &BatchJob) -> CoreResult<i64> {
    let updated_at = if job.updated_at.is_empty() {
        now_rfc3339()
    } else {
        job.updated_at.clone()
    };
    tx.execute(
        "INSERT INTO batch_jobs (
            name, template_id, enabled, schedule_kind, schedule_expr,
            default_quantity, output_dir_override, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            job.name,
            job.template_id,
            i64::from(job.enabled),
            job.schedule_kind.as_str(),
            job.schedule_expr,
            format_opt_decimal(job.default_quantity),
            job.output_dir_override,
            updated_at,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn set_sequence_floor_tx(
    tx: &Transaction<'_>,
    seller_id: i64,
    prefix: &str,
    year: i32,
    min_last_number: i64,
) -> CoreResult<()> {
    tx.execute(
        "INSERT INTO invoice_sequences (seller_id, prefix, year, last_number)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (seller_id, prefix, year)
         DO UPDATE SET last_number = MAX(last_number, excluded.last_number)",
        params![seller_id, prefix.trim(), year, min_last_number],
    )?;
    Ok(())
}
