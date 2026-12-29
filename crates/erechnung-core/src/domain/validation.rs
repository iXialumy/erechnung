use rust_decimal::Decimal;
use std::collections::HashSet;

use crate::domain::types::{
    BankAccount, CURRENCY_EUR, Client, INVOICE_TYPE_CODE_STANDARD, Invoice,
    SellerProfile, SkontoTerm, TaxCategory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub rule_id: String,
    pub severity: ValidationSeverity,
    pub field: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    pub fn push_error(
        &mut self,
        rule_id: impl Into<String>,
        field: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.issues.push(ValidationIssue {
            rule_id: rule_id.into(),
            severity: ValidationSeverity::Error,
            field: field.into(),
            message: message.into(),
        });
    }

    pub fn push_warning(
        &mut self,
        rule_id: impl Into<String>,
        field: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.issues.push(ValidationIssue {
            rule_id: rule_id.into(),
            severity: ValidationSeverity::Warning,
            field: field.into(),
            message: message.into(),
        });
    }

    pub fn is_valid(&self) -> bool {
        !self
            .issues
            .iter()
            .any(|i| i.severity == ValidationSeverity::Error)
    }

    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == ValidationSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == ValidationSeverity::Warning)
            .count()
    }

    pub fn summary(&self) -> String {
        self.issues
            .iter()
            .filter(|i| i.severity == ValidationSeverity::Error)
            .map(|i| format!("[{}] {}: {}", i.rule_id, i.field, i.message))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn is_blank(opt: Option<&str>) -> bool {
    opt.map(|s| s.trim().is_empty()).unwrap_or(true)
}

fn is_valid_country_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() == 2 && bytes.iter().all(|b| b.is_ascii_uppercase())
}

/// Validate an IBAN using ISO 13616 structure and MOD 97-10 checksum (`BR-DE-19`).
pub fn validate_iban(raw: &str) -> bool {
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();

    if clean.len() < 15 || clean.len() > 34 {
        return false;
    }

    let bytes = clean.as_bytes();
    if !bytes[0].is_ascii_uppercase()
        || !bytes[1].is_ascii_uppercase()
        || !bytes[2].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
    {
        return false;
    }
    if !bytes[4..].iter().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }

    // Move first 4 chars to end, convert A=10..Z=35, compute mod 97 == 1.
    let rearranged = format!("{}{}", &clean[4..], &clean[..4]);
    let mut remainder: u32 = 0;
    for ch in rearranged.chars() {
        if let Some(digit) = ch.to_digit(10) {
            remainder = (remainder * 10 + digit) % 97;
        } else if ch.is_ascii_uppercase() {
            let val = (ch as u32) - ('A' as u32) + 10;
            remainder = (remainder * 100 + val) % 97;
        } else {
            return false;
        }
    }
    remainder == 1
}

/// `BR-DE-27`: Seller contact phone SHOULD contain at least 3 ASCII digits.
pub fn validate_phone_br_de_27(phone: &str) -> bool {
    phone.chars().filter(|c| c.is_ascii_digit()).count() >= 3
}

/// `BR-DE-28`: Seller contact email SHOULD have exactly one `@`, flanked by at least 2 chars
/// on each side, with no whitespace and no leading or trailing dots.
pub fn validate_email_br_de_28(email: &str) -> bool {
    if email.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    if email.starts_with('.') || email.ends_with('.') {
        return false;
    }
    let parts: Vec<&str> = email.split('@').collect();
    if parts.len() != 2 {
        return false;
    }
    let (local, domain) = (parts[0], parts[1]);
    local.len() >= 2
        && domain.len() >= 2
        && !local.ends_with('.')
        && !domain.starts_with('.')
}

/// Validate `BR-DE-18` Skonto parameters.
pub fn validate_skonto_br_de_18(skonto: &SkontoTerm) -> Result<(), String> {
    if skonto.days == 0 {
        return Err("Skonto days (TAGE) must be greater than 0".to_string());
    }
    if skonto.percent <= Decimal::ZERO || skonto.percent >= Decimal::from(100) {
        return Err("Skonto percent (PROZENT) must be strictly between 0 and 100".to_string());
    }
    if let Some(basis) = skonto.basis_amount
        && basis <= Decimal::ZERO
    {
        return Err("Skonto basis amount (BASISBETRAG) must be positive".to_string());
    }
    let formatted = skonto.format_br_de_18();
    if !formatted.starts_with("#SKONTO#TAGE=") || !formatted.ends_with("#\n") {
        return Err("Skonto formatting violated BR-DE-18 syntax".to_string());
    }
    Ok(())
}

/// Validate an invoice and its parties against EN 16931 rules and (when `OutputMode` is
/// `XRechnungXml` or `ZugferdXRechnung`) all mandatory XRechnung 3.0 CIUS rules.
pub fn validate_invoice(
    invoice: &Invoice,
    seller: &SellerProfile,
    bank: &BankAccount,
    client: &Client,
) -> ValidationReport {
    let mut report = ValidationReport::default();
    let is_xrechnung = invoice.output_mode.is_xrechnung();

    // Document-level invariants
    if invoice.type_code != INVOICE_TYPE_CODE_STANDARD {
        report.push_error(
            "BR-DE-17",
            "invoice.type_code",
            format!(
                "v1 supports only Standard Invoice type code '380', got '{}'",
                invoice.type_code
            ),
        );
    }

    if invoice.currency_code != CURRENCY_EUR {
        report.push_error(
            "BR-05",
            "invoice.currency_code",
            format!(
                "v1 supports only EUR currency, got '{}'",
                invoice.currency_code
            ),
        );
    }

    if invoice.due_date < invoice.issue_date {
        report.push_error(
            "EN16931-DATES",
            "invoice.due_date",
            "due_date must not be earlier than issue_date",
        );
    }

    if let (Some(start), Some(end)) = (invoice.service_period_start, invoice.service_period_end)
        && end < start
    {
        report.push_error(
            "BR-CO-19",
            "invoice.service_period",
            "service_period_end must not be earlier than service_period_start",
        );
    }

    // Seller address & identity
    if seller.name.trim().is_empty() {
        report.push_error("BR-06", "seller.name", "Seller name is required");
    }
    if seller.address.street.trim().is_empty() {
        report.push_error(
            "BR-08",
            "seller.address.street",
            "Seller street address is required",
        );
    }
    if seller.address.postal_code.trim().is_empty() {
        report.push_error(
            "BR-DE-4",
            "seller.address.postal_code",
            "Seller postal code is required",
        );
    }
    if seller.address.city.trim().is_empty() {
        report.push_error("BR-DE-3", "seller.address.city", "Seller city is required");
    }
    if !is_valid_country_code(&seller.address.country_code) {
        report.push_error(
            "BR-09",
            "seller.address.country_code",
            "Seller country_code must be a 2-letter uppercase ISO 3166-1 alpha-2 code",
        );
    }

    // Buyer address & identity
    if client.name.trim().is_empty() {
        report.push_error("BR-07", "client.name", "Client name is required");
    }
    if client.address.street.trim().is_empty() {
        report.push_error(
            "BR-10",
            "client.address.street",
            "Client street address is required",
        );
    }
    if client.address.postal_code.trim().is_empty() {
        report.push_error(
            "BR-DE-9",
            "client.address.postal_code",
            "Client postal code is required",
        );
    }
    if client.address.city.trim().is_empty() {
        report.push_error("BR-DE-8", "client.address.city", "Client city is required");
    }
    if !is_valid_country_code(&client.address.country_code) {
        report.push_error(
            "BR-11",
            "client.address.country_code",
            "Client country_code must be a 2-letter uppercase ISO 3166-1 alpha-2 code",
        );
    }

    // Payment instructions / Bank account (BG-16 / BG-17)
    if bank.iban.trim().is_empty() {
        report.push_error("BR-DE-23-a", "bank.iban", "SEPA IBAN is required");
    } else if !validate_iban(&bank.iban) {
        report.push_error(
            "BR-DE-19",
            "bank.iban",
            format!("Invalid IBAN checksum or format: '{}'", bank.iban),
        );
    }

    // Skonto validation (BR-DE-18)
    if let Some(skonto) = &invoice.skonto
        && let Err(msg) = validate_skonto_br_de_18(skonto)
    {
        report.push_error("BR-DE-18", "invoice.skonto", msg);
    }

    // Line items (BG-25)
    if invoice.line_items.is_empty() {
        report.push_error(
            "BR-16",
            "invoice.line_items",
            "An invoice must have at least one line item",
        );
    }

    let mut seen_line_ids = HashSet::new();
    let mut used_categories = HashSet::new();
    let has_seller_vat = !is_blank(seller.vat_id.as_deref());
    let has_seller_tax = !is_blank(seller.tax_number.as_deref());
    let has_buyer_vat = !is_blank(client.vat_id.as_deref());

    for (idx, line) in invoice.line_items.iter().enumerate() {
        let prefix = format!("invoice.line_items[{idx}]");
        if line.line_id.trim().is_empty() {
            report.push_error("BR-21", format!("{prefix}.line_id"), "LineID is required");
        } else if !seen_line_ids.insert(line.line_id.clone()) {
            report.push_error(
                "BR-21",
                format!("{prefix}.line_id"),
                format!("Duplicate LineID '{}'", line.line_id),
            );
        }

        if line.name.trim().is_empty() {
            report.push_error("BR-25", format!("{prefix}.name"), "Line item name is required");
        }
        if line.unit_code.trim().is_empty() {
            report.push_error(
                "BR-23",
                format!("{prefix}.unit_code"),
                "UN/ECE Rec. 20 unit_code is required",
            );
        }
        if line.base_quantity <= Decimal::ZERO {
            report.push_error(
                "BT-149",
                format!("{prefix}.base_quantity"),
                "base_quantity must be positive",
            );
        }
        if line.vat_rate < Decimal::ZERO || line.vat_rate > Decimal::from(100) {
            report.push_error(
                "BT-152",
                format!("{prefix}.vat_rate"),
                "vat_rate must be between 0 and 100",
            );
        }

        validate_tax_category_rate(
            line.tax_category,
            line.vat_rate,
            &format!("{prefix}.vat_rate"),
            &mut report,
        );
        used_categories.insert(line.tax_category);

        if let (Some(start), Some(end)) = (line.service_period_start, line.service_period_end)
            && end < start
        {
            report.push_error(
                "BR-CO-20",
                format!("{prefix}.service_period"),
                "line service_period_end must not precede service_period_start",
            );
        }

        for (ac_idx, ac) in line.allowances_charges.iter().enumerate() {
            let ac_prefix = format!("{prefix}.allowances_charges[{ac_idx}]");
            if ac.actual_amount < Decimal::ZERO {
                report.push_error(
                    "BR-41",
                    format!("{ac_prefix}.actual_amount"),
                    "Allowance/charge actual_amount must be non-negative",
                );
            }
            if is_blank(ac.reason.as_deref()) && is_blank(ac.reason_code.as_deref()) {
                report.push_error(
                    "BR-42",
                    format!("{ac_prefix}.reason"),
                    "Line allowance/charge requires either reason or reason_code",
                );
            }
        }
    }

    // Document-level allowances & charges (BG-20 / BG-21)
    for (idx, ac) in invoice.document_allowances_charges.iter().enumerate() {
        let prefix = format!("invoice.document_allowances_charges[{idx}]");
        if ac.actual_amount < Decimal::ZERO {
            report.push_error(
                "BR-31",
                format!("{prefix}.actual_amount"),
                "Document allowance/charge actual_amount must be non-negative",
            );
        }
        if is_blank(ac.reason.as_deref()) && is_blank(ac.reason_code.as_deref()) {
            report.push_error(
                "BR-33",
                format!("{prefix}.reason"),
                "Document allowance/charge requires either reason or reason_code",
            );
        }
        match (ac.tax_category, ac.vat_rate) {
            (Some(cat), Some(rate)) => {
                validate_tax_category_rate(cat, rate, &format!("{prefix}.vat_rate"), &mut report);
                used_categories.insert(cat);
            }
            _ => {
                report.push_error(
                    "BR-32",
                    format!("{prefix}.tax_category"),
                    "Document allowance/charge must specify tax_category and vat_rate",
                );
            }
        }
    }

    // Tax category party registration requirements (BR-S-02, BR-E-02, BR-AE-02, BR-IC-02, BR-G-02, BR-Z-02, BR-DE-16)
    for cat in &used_categories {
        match cat {
            TaxCategory::Standard
            | TaxCategory::ExemptKleinunternehmer
            | TaxCategory::ExportNonEu
            | TaxCategory::ZeroRated => {
                if !has_seller_vat && !has_seller_tax {
                    report.push_error(
                        "BR-DE-16",
                        "seller.tax_registration",
                        format!(
                            "Tax category '{}' requires seller vat_id (VA) or tax_number (FC)",
                            cat.code()
                        ),
                    );
                }
            }
            TaxCategory::ReverseCharge => {
                if !has_seller_vat {
                    report.push_error(
                        "BR-AE-02",
                        "seller.vat_id",
                        "Reverse charge (AE) requires seller VAT ID (BT-31)",
                    );
                }
                if !has_buyer_vat {
                    report.push_error(
                        "BR-AE-02",
                        "client.vat_id",
                        "Reverse charge (AE) requires buyer VAT ID (BT-48)",
                    );
                }
            }
            TaxCategory::IntraCommunity => {
                if !has_seller_vat {
                    report.push_error(
                        "BR-IC-02",
                        "seller.vat_id",
                        "Intra-community supply (K) requires seller VAT ID (BT-31)",
                    );
                }
                if !has_buyer_vat {
                    report.push_error(
                        "BR-IC-02",
                        "client.vat_id",
                        "Intra-community supply (K) requires buyer VAT ID (BT-48)",
                    );
                }
            }
        }
    }

    // Mode-gated XRechnung 3.0 rules
    if is_xrechnung {
        // BR-DE-15: Buyer reference (Leitweg-ID) mandatory
        let effective_buyer_ref = invoice
            .buyer_reference
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| client.leitweg_id.as_deref().filter(|s| !s.trim().is_empty()));
        if effective_buyer_ref.is_none() {
            report.push_error(
                "BR-DE-15",
                "invoice.buyer_reference",
                "XRechnung 3.0 requires BuyerReference / Leitweg-ID (BT-10)",
            );
        }

        // PEPPOL-EN16931-R020: Seller electronic address (BT-34) mandatory
        match &seller.electronic_address {
            Some(ea) if !ea.scheme_id.trim().is_empty() && !ea.value.trim().is_empty() => {}
            _ => report.push_error(
                "PEPPOL-EN16931-R020",
                "seller.electronic_address",
                "XRechnung 3.0 requires Seller electronic address (BT-34) with EAS schemeID",
            ),
        }

        // PEPPOL-EN16931-R010: Buyer electronic address (BT-49) mandatory
        match &client.electronic_address {
            Some(ea) if !ea.scheme_id.trim().is_empty() && !ea.value.trim().is_empty() => {}
            _ => report.push_error(
                "PEPPOL-EN16931-R010",
                "client.electronic_address",
                "XRechnung 3.0 requires Buyer electronic address (BT-49) with EAS schemeID",
            ),
        }

        // BR-DE-2, BR-DE-5, BR-DE-6, BR-DE-7: Seller contact (BG-6) mandatory
        match &seller.contact {
            None => {
                report.push_error(
                    "BR-DE-2",
                    "seller.contact",
                    "XRechnung 3.0 requires Seller contact (BG-6: name, phone, email)",
                );
            }
            Some(contact) => {
                if contact.name.trim().is_empty() {
                    report.push_error(
                        "BR-DE-5",
                        "seller.contact.name",
                        "XRechnung 3.0 requires Seller contact name (BT-41)",
                    );
                }
                if contact.phone.trim().is_empty() {
                    report.push_error(
                        "BR-DE-6",
                        "seller.contact.phone",
                        "XRechnung 3.0 requires Seller contact phone (BT-42)",
                    );
                } else if !validate_phone_br_de_27(&contact.phone) {
                    report.push_warning(
                        "BR-DE-27",
                        "seller.contact.phone",
                        "Seller contact phone should contain at least 3 digits",
                    );
                }
                if contact.email.trim().is_empty() {
                    report.push_error(
                        "BR-DE-7",
                        "seller.contact.email",
                        "XRechnung 3.0 requires Seller contact email (BT-43)",
                    );
                } else if !validate_email_br_de_28(&contact.email) {
                    report.push_warning(
                        "BR-DE-28",
                        "seller.contact.email",
                        "Seller contact email should have valid syntax without spaces or leading/trailing dots",
                    );
                }
            }
        }
    }

    report
}

fn validate_tax_category_rate(
    category: TaxCategory,
    rate: Decimal,
    field: &str,
    report: &mut ValidationReport,
) {
    match category {
        TaxCategory::Standard => {
            if rate <= Decimal::ZERO {
                report.push_error(
                    "BR-S-05",
                    field,
                    "Standard VAT category (S) requires vat_rate > 0",
                );
            }
        }
        other => {
            if !rate.is_zero() {
                let rule = match other {
                    TaxCategory::ExemptKleinunternehmer => "BR-E-05",
                    TaxCategory::ReverseCharge => "BR-AE-05",
                    TaxCategory::IntraCommunity => "BR-IC-05",
                    TaxCategory::ExportNonEu => "BR-G-05",
                    TaxCategory::ZeroRated => "BR-Z-05",
                    TaxCategory::Standard => unreachable!(),
                };
                report.push_error(
                    rule,
                    field,
                    format!("VAT category '{}' requires vat_rate == 0", other.code()),
                );
            }
        }
    }
}
