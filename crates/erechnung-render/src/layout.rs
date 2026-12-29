use std::path::{Path, PathBuf};

use erechnung_core::domain::{LayoutPreset, LetterForm};
use rust_decimal::Decimal;

use crate::error::{RenderError, Result};

fn invalid(field: &'static str, reason: impl Into<String>) -> RenderError {
    RenderError::InvalidLayout {
        field,
        reason: reason.into(),
    }
}

fn in_range(field: &'static str, value: Decimal, min: Decimal, max: Decimal) -> Result<()> {
    if value < min || value > max {
        return Err(invalid(field, format!("{value} is outside {min}..={max}")));
    }
    Ok(())
}

/// Distance of the locked address window from the top edge.
pub(crate) fn window_top_mm(form: LetterForm) -> i64 {
    match form {
        LetterForm::A => 27,
        LetterForm::B => 45,
    }
}

/// Reject presets that could push content into the address window or off the page.
pub fn validate_layout(preset: &LayoutPreset) -> Result<()> {
    let mm = |value: i64| Decimal::from(value);
    in_range("margin_top_mm", preset.margin_top_mm, mm(10), mm(27))?;
    in_range("margin_bottom_mm", preset.margin_bottom_mm, mm(10), mm(40))?;
    in_range("margin_left_mm", preset.margin_left_mm, mm(20), mm(30))?;
    in_range("margin_right_mm", preset.margin_right_mm, mm(10), mm(30))?;
    in_range("font_size_pt", preset.font_size_pt, Decimal::new(85, 1), mm(11))?;

    let window_top = window_top_mm(preset.letter_form);
    in_range(
        "logo_max_height_mm",
        preset.logo_max_height_mm,
        mm(5),
        mm(window_top - 7),
    )?;

    let color = preset.accent_color_hex.strip_prefix('#').unwrap_or("");
    if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("accent_color_hex", "expected #RRGGBB"));
    }

    let columns = [
        preset.col_description_pct,
        preset.col_quantity_pct,
        preset.col_unit_price_pct,
        preset.col_total_pct,
    ];
    if columns.iter().any(|&pct| pct < 10) || columns.iter().map(|&p| u32::from(p)).sum::<u32>() != 100 {
        return Err(invalid(
            "col_*_pct",
            "each column needs at least 10 % and all four must add up to 100 %",
        ));
    }

    if preset.font_bold_path.is_some() && preset.font_regular_path.is_none() {
        return Err(invalid("font_bold_path", "requires font_regular_path"));
    }
    if let Some(path) = &preset.logo_path {
        logo_file_name(path)?;
    }
    Ok(())
}

/// Virtual file name under which the template loads the logo.
pub(crate) fn logo_file_name(path: &str) -> Result<&'static str> {
    let extension = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("png") => Ok("logo.png"),
        Some("svg") => Ok("logo.svg"),
        _ => Err(invalid("logo_path", "only PNG and SVG logos are supported")),
    }
}

pub(crate) fn read_asset(kind: &'static str, path: &str) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|source| RenderError::Asset {
        kind,
        path: PathBuf::from(path),
        source,
    })
}
