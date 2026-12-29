//! Display strings handed to the template. The template receives data only, never markup.

use erechnung_core::domain::{
    AllowanceCharge, AllowanceChargeKind, LineItem, PostalAddress, TaxCategory,
    calculate_invoice_totals, canonical_decimal_str, round_money,
};
use jiff::civil::Date;
use rust_decimal::Decimal;
use serde_json::{Value, json};

use crate::InvoiceDocument;
use crate::layout::{logo_file_name, window_top_mm};

const NBSP: &str = "\u{a0}";

pub(crate) fn view_data(
    doc: &InvoiceDocument<'_>,
    din_overlay: bool,
    attachment: Option<&str>,
) -> crate::Result<Value> {
    let InvoiceDocument {
        invoice,
        seller,
        bank_account: bank,
        client,
        layout,
    } = doc;
    let totals = calculate_invoice_totals(
        &invoice.line_items,
        &invoice.document_allowances_charges,
        invoice.prepaid_minor,
    )?;

    let number = trimmed(&invoice.invoice_number);
    let mut info = vec![
        ("Rechnungsnummer", number.unwrap_or("Entwurf").to_string()),
        ("Rechnungsdatum", date(invoice.issue_date)),
        ("Fällig am", date(invoice.due_date)),
    ];
    if let Some(period) = period(invoice.service_period_start, invoice.service_period_end) {
        info.push(("Leistungszeitraum", period));
    }
    for (label, value) in [
        ("USt-IdNr. Kunde", &client.vat_id),
        ("Leitweg-ID / Referenz", &invoice.buyer_reference),
        ("Bestellnummer", &invoice.buyer_order_reference),
        ("Vertragsnummer", &invoice.contract_reference),
    ] {
        if let Some(value) = trimmed(value) {
            info.push((label, value.to_string()));
        }
    }

    let lines = invoice
        .line_items
        .iter()
        .zip(&totals.lines)
        .map(|(line, computed)| line_view(line, computed.line_net_amount))
        .collect::<Vec<_>>();

    let mut sums = Vec::new();
    if !invoice.document_allowances_charges.is_empty() {
        sums.push(json!(["Zwischensumme", eur(totals.line_total_amount)]));
        for ac in &invoice.document_allowances_charges {
            sums.push(json!([allowance_label(ac), signed_eur(ac)]));
        }
    }
    sums.push(json!(["Nettobetrag", eur(totals.tax_basis_total_amount)]));
    for vat in &totals.vat_breakdowns {
        if vat.category != TaxCategory::ExemptKleinunternehmer {
            sums.push(json!([
                format!("USt. {} auf {}", percent(vat.rate_percent), eur(vat.basis_amount)),
                eur(vat.calculated_amount)
            ]));
        }
    }
    let prepaid = (invoice.prepaid_minor != 0).then(|| {
        json!([
            ["Bereits gezahlt", eur(-totals.total_prepaid_amount)],
            ["Zahlbetrag", eur(totals.due_payable_amount)],
        ])
    });

    let mut payment = Vec::new();
    match trimmed(&invoice.payment_term_text) {
        Some(terms) => payment.push(terms.to_string()),
        None => payment.push(format!("Zahlbar bis {} ohne Abzug.", date(invoice.due_date))),
    }
    if let Some(skonto) = &invoice.skonto {
        let basis = skonto
            .basis_amount
            .map(|amount| format!(" auf {}", eur(amount)))
            .unwrap_or_default();
        payment.push(format!(
            "{} Skonto{basis} bei Zahlung innerhalb von {} Tagen.",
            percent(skonto.percent),
            skonto.days
        ));
    }
    payment.extend(trimmed(&layout.payment_note).map(str::to_string));

    let address = &seller.address;
    let city = format!("{} {}", address.postal_code, address.city);
    let mut seller_block = vec![seller.name.clone()];
    seller_block.extend(address_lines(address));
    let contact_block = seller
        .contact
        .iter()
        .flat_map(|c| [c.name.clone(), c.phone.clone(), c.email.clone()])
        .collect::<Vec<_>>();
    let mut bank_block = vec![
        bank.bank_name.clone(),
        bank.account_holder.clone(),
        format!("IBAN{NBSP}{}", grouped_iban(&bank.iban)),
    ];
    bank_block.extend(trimmed(&bank.bic).map(|bic| format!("BIC {bic}")));
    let mut tax_block = Vec::new();
    tax_block.extend(trimmed(&seller.vat_id).map(|id| format!("USt-IdNr. {id}")));
    tax_block.extend(trimmed(&seller.tax_number).map(|id| format!("Steuernummer {id}")));

    let footer: Vec<_> = [seller_block, contact_block, bank_block, tax_block]
        .into_iter()
        .filter(|block| !block.is_empty())
        .collect();

    let mut recipient = vec![client.name.clone()];
    recipient.extend(address_lines(&client.address));

    let mm = |value: Decimal| canonical_decimal_str(value);
    Ok(json!({
        "layout": {
            "window_top": window_top_mm(layout.letter_form),
            "form": layout.letter_form.as_str(),
            "margin_top": mm(layout.margin_top_mm),
            "margin_bottom": mm(layout.margin_bottom_mm),
            "margin_left": mm(layout.margin_left_mm),
            "margin_right": mm(layout.margin_right_mm),
            "font": layout.font_family,
            "font_size": mm(layout.font_size_pt),
            "accent": layout.accent_color_hex,
            "logo": layout.logo_path.as_deref().map(logo_file_name).transpose()?,
            "logo_max_height": mm(layout.logo_max_height_mm),
            "header_text": trimmed(&layout.header_text),
            "footer_text": trimmed(&layout.footer_text),
            "columns": [
                layout.col_description_pct,
                layout.col_quantity_pct,
                layout.col_unit_price_pct,
                layout.col_total_pct,
            ],
            "fold_marks": layout.show_fold_marks,
            "overlay": din_overlay,
        },
        "attachment": attachment,
        "title": match number {
            Some(number) => format!("Rechnung {number}"),
            None => "Rechnung (Entwurf)".to_string(),
        },
        "seller_name": seller.name,
        "seller_subtitle": trimmed(&seller.subtitle),
        "return_address": format!("{} · {} · {city}", seller.name, address.street),
        "recipient": recipient,
        "info": info,
        "lines": lines,
        "sums": sums,
        "grand_total": eur(totals.grand_total_amount),
        "prepaid": prepaid,
        "exemptions": totals
            .vat_breakdowns
            .iter()
            .filter_map(|vat| vat.exemption_reason.as_deref())
            .collect::<Vec<_>>(),
        "payment": payment,
        "notes": invoice.notes.iter().map(|note| &note.content).collect::<Vec<_>>(),
        "footer": footer,
    }))
}

fn line_view(line: &LineItem, net: Decimal) -> Value {
    let mut details = Vec::new();
    details.extend(trimmed(&line.description).map(str::to_string));
    details.extend(
        period(line.service_period_start, line.service_period_end)
            .map(|period| format!("Leistungszeitraum: {period}")),
    );
    for ac in &line.allowances_charges {
        details.push(format!("{}: {}", allowance_label(ac), signed_eur(ac)));
    }

    let unit = unit_label(&line.unit_code);
    let base = line.base_quantity;
    json!({
        "id": line.line_id,
        "name": line.name,
        "details": details,
        "quantity": format!("{}{NBSP}{unit}", number(line.quantity, 0)),
        "unit_price": format!("{}{NBSP}€", number(line.net_unit_price, 2)),
        "price_basis": (!base.is_zero() && base != Decimal::ONE)
            .then(|| format!("je {}{NBSP}{unit}", number(base, 0))),
        "vat": match line.tax_category {
            TaxCategory::ExemptKleinunternehmer => "–".to_string(),
            _ => percent(line.vat_rate),
        },
        "total": eur(net),
    })
}

fn trimmed(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn address_lines(address: &PostalAddress) -> Vec<String> {
    let mut lines = vec![address.street.clone()];
    lines.extend(trimmed(&address.additional_line).map(str::to_string));
    lines.push(format!("{} {}", address.postal_code, address.city));
    if address.country_code != "DE" {
        lines.push(country_name(&address.country_code).to_string());
    }
    lines
}

fn date(date: Date) -> String {
    format!("{:02}.{:02}.{:04}", date.day(), date.month(), date.year())
}

fn period(start: Option<Date>, end: Option<Date>) -> Option<String> {
    match (start, end) {
        (Some(start), Some(end)) if start == end => Some(date(start)),
        (Some(start), Some(end)) => Some(format!("{} – {}", date(start), date(end))),
        (Some(start), None) => Some(format!("ab {}", date(start))),
        (None, Some(end)) => Some(format!("bis {}", date(end))),
        (None, None) => None,
    }
}

/// German number format that never drops significant decimals.
fn number(value: Decimal, min_decimals: u32) -> String {
    let mut value = value.normalize();
    if value.scale() < min_decimals {
        value.rescale(min_decimals);
    }
    let plain = value.abs().to_string();
    let (integer, fraction) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut out = String::new();
    if value.is_sign_negative() && !value.is_zero() {
        out.push('−');
    }
    for (index, digit) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push(',');
        out.push_str(fraction);
    }
    out
}

fn eur(value: Decimal) -> String {
    format!("{}{NBSP}€", number(round_money(value), 2))
}

fn percent(value: Decimal) -> String {
    format!("{}{NBSP}%", number(value, 0))
}

fn signed_eur(ac: &AllowanceCharge) -> String {
    match ac.kind {
        AllowanceChargeKind::Allowance => eur(-ac.actual_amount),
        AllowanceChargeKind::Charge => eur(ac.actual_amount),
    }
}

fn allowance_label(ac: &AllowanceCharge) -> String {
    let label = trimmed(&ac.reason).unwrap_or(match ac.kind {
        AllowanceChargeKind::Allowance => "Rabatt",
        AllowanceChargeKind::Charge => "Zuschlag",
    });
    match ac.calculation_percent {
        Some(pct) => format!("{label} ({})", percent(pct)),
        None => label.to_string(),
    }
}

fn grouped_iban(iban: &str) -> String {
    let compact: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    compact
        .chunks(4)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(NBSP)
}

fn unit_label(code: &str) -> &str {
    match code {
        "HUR" => "Std.",
        "MIN" => "Min.",
        "DAY" => "Tage",
        "WEE" => "Wochen",
        "MON" => "Monate",
        "ANN" => "Jahre",
        "C62" | "H87" => "Stk.",
        "LS" => "pauschal",
        "KGM" => "kg",
        "MTR" => "m",
        "MTK" => "m²",
        "LTR" => "l",
        "KMT" => "km",
        "KWH" => "kWh",
        other => other,
    }
}

/// DIN 5008 prints the destination country in capitals; unknown codes are printed as they are.
fn country_name(code: &str) -> &str {
    match code {
        "AT" => "ÖSTERREICH",
        "BE" => "BELGIEN",
        "BG" => "BULGARIEN",
        "CH" => "SCHWEIZ",
        "CY" => "ZYPERN",
        "CZ" => "TSCHECHIEN",
        "DK" => "DÄNEMARK",
        "EE" => "ESTLAND",
        "ES" => "SPANIEN",
        "FI" => "FINNLAND",
        "FR" => "FRANKREICH",
        "GB" => "VEREINIGTES KÖNIGREICH",
        "GR" => "GRIECHENLAND",
        "HR" => "KROATIEN",
        "HU" => "UNGARN",
        "IE" => "IRLAND",
        "IT" => "ITALIEN",
        "LI" => "LIECHTENSTEIN",
        "LT" => "LITAUEN",
        "LU" => "LUXEMBURG",
        "LV" => "LETTLAND",
        "MT" => "MALTA",
        "NL" => "NIEDERLANDE",
        "NO" => "NORWEGEN",
        "PL" => "POLEN",
        "PT" => "PORTUGAL",
        "RO" => "RUMÄNIEN",
        "SE" => "SCHWEDEN",
        "SI" => "SLOWENIEN",
        "SK" => "SLOWAKEI",
        "US" => "VEREINIGTE STAATEN VON AMERIKA",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_number_format() {
        let dec = |s: &str| s.parse::<Decimal>().unwrap();
        assert_eq!(eur(dec("1234567.891")), "1.234.567,89\u{a0}€");
        assert_eq!(eur(dec("-100")), "−100,00\u{a0}€");
        assert_eq!(number(dec("0.0875"), 2), "0,0875");
        assert_eq!(number(dec("7.50"), 0), "7,5");
        assert_eq!(number(dec("1000"), 0), "1.000");
    }
}
