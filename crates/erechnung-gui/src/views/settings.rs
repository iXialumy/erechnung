//! `Settings` tab: DB path & `config.toml` summary, `VACUUM INTO` backup, legacy JSON import,
//! `LayoutPreset` management, and `PRAGMA data_version` freshness polling status.

use iced::widget::{Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

use crate::state::{App, Message};
use crate::style::{
    MUTED, PillTone, input_style, primary_button, subtle_button, surface_style, surface2_style,
};
use crate::views::{pill, section_heading};

pub fn view(app: &App) -> Element<'_, Message> {
    let storage_card = container(
        column![
            section_heading("STORAGE & BOOTSTRAP CONFIGURATION"),
            row![
                text("SQLite Database (WAL):")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fixed(180.0)),
                text(app.paths.database_path.display().to_string()).size(12),
            ]
            .spacing(8),
            row![
                text("config.toml Path:")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fixed(180.0)),
                text(app.paths.config_path.display().to_string()).size(12),
                pill(
                    if app.config_toml_exists {
                        "Loaded"
                    } else {
                        "OS Defaults"
                    },
                    if app.config_toml_exists {
                        PillTone::Info
                    } else {
                        PillTone::Neutral
                    }
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text("Default Output Dir:")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fixed(180.0)),
                text(app.paths.default_output_dir.display().to_string()).size(12),
            ]
            .spacing(8),
            row![
                text("PRAGMA data_version:")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fixed(180.0)),
                text(format!(
                    "v{} (external CLI syncs: {})",
                    app.last_data_version, app.external_sync_count
                ))
                .size(12),
                Space::new().width(Length::Fill),
                button(text("Check Now").size(11))
                    .padding([4, 9])
                    .style(subtle_button(false))
                    .on_press(Message::PollDataVersion),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            container(text(&app.config_toml_summary).size(11).color(MUTED))
                .padding(8)
                .width(Length::Fill)
                .style(surface2_style),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    let maintenance_card = container(
        column![
            section_heading("BACKUP & LEGACY MIGRATION"),
            row![
                column![
                    text("Live SQLite Backup (VACUUM INTO)").size(13),
                    text("Creates a consistent, compacted single-file backup while GUI & CLI are running in WAL mode.")
                        .size(11)
                        .color(MUTED),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text("Backup Database...").size(12))
                    .padding([6, 12])
                    .style(primary_button)
                    .on_press(Message::BackupDatabase),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                column![
                    text("One-Time Legacy PowerShell Import").size(13),
                    text("Import legacy config.json and optional state.json into SQLite (Seller, Bank, Client, Template, BatchJob, Sequences).")
                        .size(11)
                        .color(MUTED),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text("Import config.json...").size(12))
                    .padding([6, 12])
                    .style(subtle_button(false))
                    .on_press(Message::ImportLegacyJson),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(12),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    let mut presets_col = column![
        section_heading("DIN 5008 LAYOUT PRESETS"),
        row![
            text_input(
                "New preset name (clones active Compose layout)",
                &app.new_preset_name
            )
            .on_input(Message::SetNewPresetName)
            .style(input_style)
            .size(12)
            .width(Length::Fill),
            button(text("Save Active as New Preset").size(12))
                .padding([6, 12])
                .style(primary_button)
                .on_press(Message::SaveLayoutPresetAsNew),
        ]
        .spacing(8),
    ]
    .spacing(8);

    for preset in &app.layout_presets {
        presets_col = presets_col.push(
            container(
                row![
                    text(&preset.name).size(12).width(Length::FillPortion(3)),
                    text(format!(
                        "Form {} | {} {}pt | {}",
                        preset.letter_form.as_str(),
                        preset.font_family,
                        preset.font_size_pt,
                        preset.accent_color_hex
                    ))
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(4)),
                    if preset.is_default {
                        pill("Default", PillTone::Ok)
                    } else {
                        button(text("Set Default").size(11))
                            .padding([3, 8])
                            .style(subtle_button(false))
                            .on_press(Message::SetDefaultLayoutPreset(preset.id))
                            .into()
                    },
                    button(text("Load").size(11))
                        .padding([3, 8])
                        .style(subtle_button(app.layout_draft.id == preset.id))
                        .on_press(Message::SelectLayoutPreset(preset.id)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([7, 10])
            .width(Length::Fill)
            .style(surface2_style),
        );
    }

    let presets_card = container(presets_col)
        .padding(14)
        .width(Length::Fill)
        .style(surface_style);

    scrollable(
        container(
            column![storage_card, maintenance_card, presets_card]
                .spacing(14)
                .width(Length::Fill),
        )
        .padding(20)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
