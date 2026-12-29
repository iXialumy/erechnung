use rust_decimal::Decimal;
use std::collections::BTreeMap;

use crate::domain::money::{decimal_to_minor, minor_to_decimal, round_money};
use crate::domain::types::{AllowanceCharge, AllowanceChargeKind, LineItem, TaxCategory};
use crate::error::CoreResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputedLineItem {
    pub line_id: String,
    pub line_net_amount: Decimal,
    pub line_net_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatBreakdown {
    pub category: TaxCategory,
    pub rate_percent: Decimal,
    pub basis_amount: Decimal,
    pub calculated_amount: Decimal,
    pub exemption_reason: Option<String>,
    pub exemption_reason_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceTotals {
    pub lines: Vec<ComputedLineItem>,
    pub vat_breakdowns: Vec<VatBreakdown>,
    /// `BT-106`: Sum of invoice line net amounts (`BR-CO-10`).
    pub line_total_amount: Decimal,
    /// `BT-107`: Sum of allowances on document level (`BR-CO-11`).
    pub allowance_total_amount: Decimal,
    /// `BT-108`: Sum of charges on document level (`BR-CO-12`).
    pub charge_total_amount: Decimal,
    /// `BT-109`: Invoice total amount without VAT (`BR-CO-13`).
    pub tax_basis_total_amount: Decimal,
    /// `BT-110`: Invoice total VAT amount (`BR-CO-14`).
    pub tax_total_amount: Decimal,
    /// `BT-112`: Invoice total amount with VAT (`BR-CO-15`).
    pub grand_total_amount: Decimal,
    /// `BT-113`: Paid amount (prepaid).
    pub total_prepaid_amount: Decimal,
    /// `BT-115`: Amount due for payment (`BR-CO-16`).
    pub due_payable_amount: Decimal,
    /// Exact minor-unit totals for SQLite `INTEGER` storage.
    pub net_minor: i64,
    pub vat_minor: i64,
    pub gross_minor: i64,
    pub due_payable_minor: i64,
}

/// Compute all EN 16931 line, VAT breakdown (`BG-23`), and header monetary totals (`BG-22`)
/// using `RoundingStrategy::MidpointAwayFromZero`, satisfying `BR-CO-10` through `BR-CO-17`.
pub fn calculate_invoice_totals(
    line_items: &[LineItem],
    document_allowances_charges: &[AllowanceCharge],
    prepaid_minor: i64,
) -> CoreResult<InvoiceTotals> {
    let mut computed_lines = Vec::with_capacity(line_items.len());
    let mut line_total_amount = Decimal::ZERO;
    let mut buckets: BTreeMap<(TaxCategory, Decimal), Decimal> = BTreeMap::new();

    for line in line_items {
        let base_qty = if line.base_quantity.is_zero() {
            Decimal::ONE
        } else {
            line.base_quantity
        };

        let mut line_charges = Decimal::ZERO;
        let mut line_allowances = Decimal::ZERO;
        for ac in &line.allowances_charges {
            let amt = round_money(ac.actual_amount);
            match ac.kind {
                AllowanceChargeKind::Charge => line_charges += amt,
                AllowanceChargeKind::Allowance => line_allowances += amt,
            }
        }

        let gross_line = line.quantity * (line.net_unit_price / base_qty);
        let line_net_amount = round_money(gross_line + line_charges - line_allowances);
        let line_net_minor = decimal_to_minor(line_net_amount)?;

        line_total_amount += line_net_amount;

        let normalized_rate = line.vat_rate.normalize();
        *buckets
            .entry((line.tax_category, normalized_rate))
            .or_insert(Decimal::ZERO) += line_net_amount;

        computed_lines.push(ComputedLineItem {
            line_id: line.line_id.clone(),
            line_net_amount,
            line_net_minor,
        });
    }

    let mut allowance_total_amount = Decimal::ZERO;
    let mut charge_total_amount = Decimal::ZERO;

    for ac in document_allowances_charges {
        let amt = round_money(ac.actual_amount);
        let category = ac.tax_category.unwrap_or(TaxCategory::Standard);
        let rate = ac.vat_rate.unwrap_or(Decimal::ZERO).normalize();
        let entry = buckets.entry((category, rate)).or_insert(Decimal::ZERO);

        match ac.kind {
            AllowanceChargeKind::Allowance => {
                allowance_total_amount += amt;
                *entry -= amt;
            }
            AllowanceChargeKind::Charge => {
                charge_total_amount += amt;
                *entry += amt;
            }
        }
    }

    let mut vat_breakdowns = Vec::with_capacity(buckets.len());
    let mut tax_total_amount = Decimal::ZERO;
    let hundred = Decimal::from(100);

    for ((category, rate_percent), basis_amount) in buckets {
        let basis_rounded = round_money(basis_amount);
        let calculated_amount = round_money(basis_rounded * rate_percent / hundred);
        tax_total_amount += calculated_amount;

        vat_breakdowns.push(VatBreakdown {
            category,
            rate_percent,
            basis_amount: basis_rounded,
            calculated_amount,
            exemption_reason: category.default_exemption_reason().map(str::to_string),
            exemption_reason_code: category.default_exemption_reason_code().map(str::to_string),
        });
    }

    // BR-CO-13: BT-109 = BT-106 - BT-107 + BT-108
    let tax_basis_total_amount =
        round_money(line_total_amount - allowance_total_amount + charge_total_amount);
    let tax_total_amount = round_money(tax_total_amount);
    // BR-CO-15: BT-112 = BT-109 + BT-110
    let grand_total_amount = round_money(tax_basis_total_amount + tax_total_amount);
    let total_prepaid_amount = minor_to_decimal(prepaid_minor);
    // BR-CO-16: BT-115 = BT-112 - BT-113
    let due_payable_amount = round_money(grand_total_amount - total_prepaid_amount);

    let net_minor = decimal_to_minor(tax_basis_total_amount)?;
    let vat_minor = decimal_to_minor(tax_total_amount)?;
    let gross_minor = decimal_to_minor(grand_total_amount)?;
    let due_payable_minor = decimal_to_minor(due_payable_amount)?;

    Ok(InvoiceTotals {
        lines: computed_lines,
        vat_breakdowns,
        line_total_amount: round_money(line_total_amount),
        allowance_total_amount: round_money(allowance_total_amount),
        charge_total_amount: round_money(charge_total_amount),
        tax_basis_total_amount,
        tax_total_amount,
        grand_total_amount,
        total_prepaid_amount,
        due_payable_amount,
        net_minor,
        vat_minor,
        gross_minor,
        due_payable_minor,
    })
}
