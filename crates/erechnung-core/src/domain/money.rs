use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use std::str::FromStr;

use crate::error::{CoreError, CoreResult};

/// Round a monetary amount to 2 decimal places using German commercial rounding
/// (Half Away From Zero / kaufmännisches Runden).
pub fn round_money(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// Convert a EUR `Decimal` amount into exact 64-bit integer minor units (euro cents)
/// using `MidpointAwayFromZero` rounding.
pub fn decimal_to_minor(value: Decimal) -> CoreResult<i64> {
    let rounded = round_money(value);
    let scaled = (rounded * Decimal::from(100)).trunc();
    scaled.to_i64().ok_or_else(|| CoreError::InvalidDecimal {
        value: value.to_string(),
        reason: "value overflows i64 minor units".to_string(),
    })
}

/// Convert exact 64-bit integer minor units (euro cents) back to a `Decimal` with scale 2.
pub fn minor_to_decimal(minor: i64) -> Decimal {
    Decimal::new(minor, 2)
}

/// Format a `Decimal` as a canonical lossless string for SQLite `TEXT` storage.
/// Trailing fractional zeros are normalized while preserving exact value.
pub fn canonical_decimal_str(value: Decimal) -> String {
    let normalized = value.normalize();
    if normalized.is_zero() {
        "0".to_string()
    } else {
        normalized.to_string()
    }
}

/// Parse a canonical `TEXT` decimal string back into `rust_decimal::Decimal`.
pub fn parse_decimal_str(raw: &str) -> CoreResult<Decimal> {
    let trimmed = raw.trim();
    Decimal::from_str(trimmed).map_err(|e| CoreError::InvalidDecimal {
        value: raw.to_string(),
        reason: e.to_string(),
    })
}

/// Format a monetary amount with exactly 2 decimal places for CII XML (`0.00`).
pub fn format_amount_2dp(value: Decimal) -> String {
    format!("{:.2}", round_money(value))
}

/// Format a quantity for CII XML (`BT-129`): strip redundant trailing zeros, keep integer form when whole.
pub fn format_quantity(value: Decimal) -> String {
    canonical_decimal_str(value)
}

/// Format a percentage/VAT rate for CII XML (`BT-119`, `BT-152`, `BT-94`): strip redundant trailing zeros.
pub fn format_rate(value: Decimal) -> String {
    canonical_decimal_str(value)
}
