//! Variant B dark workspace color palette and reusable iced style functions.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Theme};

pub const BG: Color = Color::from_rgb(0.059, 0.067, 0.090); // #0f1117
pub const CANVAS_BG: Color = Color::from_rgb(0.043, 0.051, 0.071); // #0b0d12
pub const SURFACE: Color = Color::from_rgb(0.086, 0.098, 0.133); // #161922
pub const SURFACE_2: Color = Color::from_rgb(0.118, 0.133, 0.188); // #1e2230
pub const BORDER: Color = Color::from_rgb(0.165, 0.188, 0.259); // #2a3042
pub const TEXT: Color = Color::from_rgb(0.902, 0.914, 0.949); // #e6e9f2
pub const MUTED: Color = Color::from_rgb(0.545, 0.576, 0.655); // #8b93a7
pub const ACCENT: Color = Color::from_rgb(0.231, 0.510, 0.965); // #3b82f6
pub const OK: Color = Color::from_rgb(0.133, 0.773, 0.369); // #22c55e
pub const WARN: Color = Color::from_rgb(0.961, 0.620, 0.043); // #f59e0b
pub const ERR: Color = Color::from_rgb(0.937, 0.267, 0.267); // #ef4444

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Ok,
    Warn,
    Err,
    Info,
    Neutral,
}

pub fn topbar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn surface_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 6.0.into(),
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn surface2_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE_2)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 6.0.into(),
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn app_bg_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn canvas_shell_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CANVAS_BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn pill_style(tone: PillTone) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let (bg, border, fg) = match tone {
            PillTone::Ok => (
                Color::from_rgba(0.133, 0.773, 0.369, 0.14),
                Color::from_rgba(0.133, 0.773, 0.369, 0.35),
                Color::from_rgb(0.525, 0.937, 0.675),
            ),
            PillTone::Warn => (
                Color::from_rgba(0.961, 0.620, 0.043, 0.14),
                Color::from_rgba(0.961, 0.620, 0.043, 0.35),
                Color::from_rgb(0.988, 0.827, 0.302),
            ),
            PillTone::Err => (
                Color::from_rgba(0.937, 0.267, 0.267, 0.14),
                Color::from_rgba(0.937, 0.267, 0.267, 0.35),
                Color::from_rgb(0.988, 0.647, 0.647),
            ),
            PillTone::Info => (
                Color::from_rgba(0.231, 0.510, 0.965, 0.16),
                Color::from_rgba(0.231, 0.510, 0.965, 0.40),
                Color::from_rgb(0.576, 0.773, 0.992),
            ),
            PillTone::Neutral => (SURFACE_2, BORDER, TEXT),
        };
        container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border,
                width: 1.0,
                radius: 999.0.into(),
            },
            text_color: Some(fg),
            ..container::Style::default()
        }
    }
}

pub fn nav_tab_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            SURFACE_2
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.04)
        } else {
            Color::TRANSPARENT
        };
        let border_color = if active { BORDER } else { Color::TRANSPARENT };
        let fg = if active { TEXT } else { MUTED };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    }
}

pub fn subtle_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (bg, border, fg) = if active {
            (
                Color::from_rgba(0.231, 0.510, 0.965, 0.18),
                ACCENT,
                Color::from_rgb(0.576, 0.773, 0.992),
            )
        } else if matches!(status, button::Status::Hovered) {
            (SURFACE_2, Color::from_rgb(0.294, 0.333, 0.459), TEXT)
        } else {
            (SURFACE_2, BORDER, TEXT)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Disabled => Color::from_rgba(0.231, 0.510, 0.965, 0.35),
        button::Status::Hovered => Color::from_rgb(0.30, 0.56, 0.98),
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            color: bg,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn danger_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(0.937, 0.267, 0.267, 0.28),
        _ => Color::from_rgba(0.937, 0.267, 0.267, 0.14),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::from_rgb(0.988, 0.647, 0.647),
        border: Border {
            color: Color::from_rgba(0.937, 0.267, 0.267, 0.40),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered => Color::from_rgb(0.294, 0.333, 0.459),
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(BG),
        border: Border {
            color: border,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: Color::from_rgba(0.231, 0.510, 0.965, 0.35),
    }
}
