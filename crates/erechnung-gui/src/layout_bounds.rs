//! DIN 5008 layout guardrail bounds and safe clamping helpers matching `erechnung-render`.

use erechnung_core::domain::{LayoutPreset, LetterForm};
use iced::Color;
use rust_decimal::Decimal;

pub const MARGIN_TOP_MIN_MM: f32 = 10.0;
pub const MARGIN_TOP_MAX_MM: f32 = 27.0;

pub const MARGIN_BOTTOM_MIN_MM: f32 = 10.0;
pub const MARGIN_BOTTOM_MAX_MM: f32 = 40.0;

pub const MARGIN_LEFT_MIN_MM: f32 = 20.0;
pub const MARGIN_LEFT_MAX_MM: f32 = 30.0;

pub const MARGIN_RIGHT_MIN_MM: f32 = 10.0;
pub const MARGIN_RIGHT_MAX_MM: f32 = 30.0;

pub const FONT_SIZE_MIN_PT: f32 = 8.5;
pub const FONT_SIZE_MAX_PT: f32 = 11.0;

pub const LOGO_HEIGHT_MIN_MM: f32 = 5.0;

pub const MIN_COLUMN_PCT: u8 = 10;

/// Top distance of the locked 85 x 45 mm DIN 5008 address window from the top page edge.
pub fn address_window_top_mm(form: LetterForm) -> f32 {
    match form {
        LetterForm::A => 27.0,
        LetterForm::B => 45.0,
    }
}

/// Maximum allowed logo height (mm) so the logo never collides with the locked DIN 5008 address window.
pub fn max_logo_height_mm(form: LetterForm) -> f32 {
    address_window_top_mm(form) - 7.0
}

/// Convert a clamped float rounded to 0.5 steps into a `Decimal`.
pub fn half_step_decimal(value: f32, min: f32, max: f32) -> Decimal {
    let clamped = value.clamp(min, max);
    let halves = (clamped * 2.0).round() as i64;
    Decimal::new(halves * 5, 1).normalize()
}

/// Convert a clamped integer mm value into a `Decimal`.
pub fn integer_decimal(value: f32, min: f32, max: f32) -> Decimal {
    let clamped = value.clamp(min, max).round() as i64;
    Decimal::from(clamped)
}

/// Clamp all numeric guardrails on a `LayoutPreset` so it always passes `erechnung_render::validate_layout`.
pub fn clamp_layout_preset(preset: &mut LayoutPreset) {
    let clamp_dec = |d: Decimal, min: Decimal, max: Decimal| -> Decimal {
        if d < min {
            min
        } else if d > max {
            max
        } else {
            d
        }
    };

    preset.margin_top_mm = clamp_dec(preset.margin_top_mm, Decimal::from(10), Decimal::from(27));
    preset.margin_bottom_mm = clamp_dec(
        preset.margin_bottom_mm,
        Decimal::from(10),
        Decimal::from(40),
    );
    preset.margin_left_mm = clamp_dec(preset.margin_left_mm, Decimal::from(20), Decimal::from(30));
    preset.margin_right_mm =
        clamp_dec(preset.margin_right_mm, Decimal::from(10), Decimal::from(30));
    preset.font_size_pt = clamp_dec(preset.font_size_pt, Decimal::new(85, 1), Decimal::from(11));

    let logo_max = Decimal::from(max_logo_height_mm(preset.letter_form) as i64);
    preset.logo_max_height_mm = clamp_dec(preset.logo_max_height_mm, Decimal::from(5), logo_max);

    let cols = normalize_columns([
        preset.col_description_pct,
        preset.col_quantity_pct,
        preset.col_unit_price_pct,
        preset.col_total_pct,
    ]);
    preset.col_description_pct = cols[0];
    preset.col_quantity_pct = cols[1];
    preset.col_unit_price_pct = cols[2];
    preset.col_total_pct = cols[3];

    if parse_hex_color(&preset.accent_color_hex).is_none() {
        preset.accent_color_hex = "#1F4E79".to_string();
    }
    if preset.font_regular_path.is_none() {
        preset.font_bold_path = None;
    }
}

/// Update one of the 4 table column percentages (`0..=3`) while keeping every column `>= 10`
/// and the sum strictly equal to `100`.
pub fn set_column_pct(cols: [u8; 4], idx: usize, requested: u8) -> [u8; 4] {
    if idx >= 4 {
        return normalize_columns(cols);
    }
    let max_for_one = 100 - 3 * MIN_COLUMN_PCT; // 70
    let target = requested.clamp(MIN_COLUMN_PCT, max_for_one);
    let mut out = cols;
    out[idx] = target;

    // Distribute the remaining (100 - target) across the other 3 columns.
    let remaining_target = i32::from(100 - target);
    let other_indices: Vec<usize> = (0..4).filter(|&i| i != idx).collect();
    for &i in &other_indices {
        out[i] = out[i].max(MIN_COLUMN_PCT);
    }
    let mut diff = remaining_target
        - other_indices
            .iter()
            .map(|&i| i32::from(out[i]))
            .sum::<i32>();

    // Prefer absorbing delta in description (index 0) first if it's not the edited column, then others.
    let mut order = other_indices;
    order.sort_by_key(|&i| if i == 0 { 0 } else { i + 1 });

    while diff != 0 {
        let mut progressed = false;
        for &i in &order {
            if diff > 0 && out[i] < max_for_one {
                out[i] += 1;
                diff -= 1;
                progressed = true;
            } else if diff < 0 && out[i] > MIN_COLUMN_PCT {
                out[i] -= 1;
                diff += 1;
                progressed = true;
            }
            if diff == 0 {
                break;
            }
        }
        if !progressed {
            break;
        }
    }
    out
}

pub fn normalize_columns(mut cols: [u8; 4]) -> [u8; 4] {
    for c in &mut cols {
        *c = (*c).clamp(MIN_COLUMN_PCT, 70);
    }
    set_column_pct(cols, 0, cols[0])
}

/// Parse `#RRGGBB` into an `iced::Color`.
pub fn parse_hex_color(hex: &str) -> Option<Color> {
    let raw = hex.trim().strip_prefix('#')?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some(Color::from_rgb8(r, g, b))
}

/// Format an `iced::Color` as uppercase `#RRGGBB`.
pub fn format_hex_color(color: Color) -> String {
    let r = (color.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (color.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (color.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}
