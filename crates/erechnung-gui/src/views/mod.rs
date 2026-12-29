//! Variant B — Document-First Workspace top bar and tab views.

pub mod batch;
pub mod compose;
pub mod ledger;
pub mod parties;
pub mod settings;

use erechnung_core::domain::OutputMode;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length};

use crate::state::{ActiveTab, App, Message};
use crate::style::{
    MUTED, PillTone, app_bg_style, nav_tab_button, pill_style, primary_button, subtle_button,
    topbar_style,
};

pub fn output_mode_label(mode: OutputMode) -> &'static str {
    match mode {
        OutputMode::ZugferdEn16931 => "ZUGFeRD EN 16931",
        OutputMode::XRechnungXml => "XRechnung XML",
        OutputMode::ZugferdXRechnung => "ZUGFeRD XRechnung",
    }
}

pub fn pill<'a>(label: impl Into<String>, tone: PillTone) -> Element<'a, Message> {
    container(text(label.into()).size(11))
        .padding([3, 9])
        .style(pill_style(tone))
        .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let tabs: [(ActiveTab, &str); 5] = [
        (ActiveTab::Compose, "Compose & Preview"),
        (ActiveTab::Parties, "Clients & Sellers"),
        (ActiveTab::Ledger, "Ledger"),
        (ActiveTab::BatchJobs, "Batch Jobs"),
        (ActiveTab::Settings, "Settings"),
    ];

    let mut tab_bar = row![].spacing(4).align_y(Alignment::Center);
    for (tab, label) in tabs {
        tab_bar = tab_bar.push(
            button(text(label).size(13))
                .padding([6, 11])
                .style(nav_tab_button(app.active_tab == tab))
                .on_press(Message::SelectTab(tab)),
        );
    }

    let mode_tone = if app.draft.output_mode.is_xrechnung() {
        PillTone::Info
    } else {
        PillTone::Ok
    };

    let mut right_actions = row![pill(output_mode_label(app.draft.output_mode), mode_tone),]
        .spacing(8)
        .align_y(Alignment::Center);

    if app.active_tab == ActiveTab::Compose {
        let toggle_label = if app.inspector_collapsed {
            "Show Inspector"
        } else {
            "Hide Inspector"
        };
        right_actions = right_actions.push(
            button(text(toggle_label).size(12))
                .padding([5, 10])
                .style(subtle_button(false))
                .on_press(Message::ToggleInspector),
        );
    }

    let mut finalize_btn = button(text("Finalize & Export").size(12))
        .padding([6, 12])
        .style(primary_button);
    if app.validation.is_valid() {
        finalize_btn = finalize_btn.on_press(Message::FinalizeAndExport);
    }
    right_actions = right_actions.push(finalize_btn);

    let topbar = container(
        row![
            text("erechnung").size(15),
            Space::new().width(14),
            tab_bar,
            Space::new().width(Length::Fill),
            right_actions,
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 14])
    .style(topbar_style);

    let mut root = column![topbar].width(Length::Fill).height(Length::Fill);

    if let Some((tone, msg)) = &app.status_banner {
        let banner = container(
            row![
                pill(
                    match tone {
                        PillTone::Ok => "OK",
                        PillTone::Warn => "WARN",
                        PillTone::Err => "ERROR",
                        PillTone::Info => "INFO",
                        PillTone::Neutral => "STATUS",
                    },
                    *tone
                ),
                text(msg.as_str()).size(12),
                Space::new().width(Length::Fill),
                button(text("Dismiss").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::DismissBanner),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 14])
        .style(topbar_style);
        root = root.push(banner);
    }

    let body: Element<'_, Message> = match app.active_tab {
        ActiveTab::Compose => compose::view(app),
        ActiveTab::Parties => parties::view(app),
        ActiveTab::Ledger => ledger::view(app),
        ActiveTab::BatchJobs => batch::view(app),
        ActiveTab::Settings => settings::view(app),
    };

    root = root.push(body);

    container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(app_bg_style)
        .into()
}

pub fn section_heading<'a>(label: &'a str) -> Element<'a, Message> {
    text(label).size(11).color(MUTED).into()
}
