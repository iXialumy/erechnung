//! `Ledger` tab: full-width invoice history table with search/filter, historical preview
//! (`hayro` original PDF vs `typst-render` immutable `InvoiceSnapshot` fallback badge),
//! "Open in OS viewer", and deterministic re-export.

use erechnung_core::domain::{InvoiceStatus, LetterForm, OutputMode};
use iced::widget::{Canvas, Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

use crate::ledger_preview::LedgerPreviewSource;
use crate::preview::PreviewCanvas;
use crate::state::{ALL_OUTPUT_MODES, App, Message};
use crate::style::{
    MUTED, PillTone, canvas_shell_style, input_style, subtle_button, surface_style, surface2_style,
    topbar_style,
};
use crate::views::{output_mode_label, pill};

pub fn view(app: &App) -> Element<'_, Message> {
    let filtered = app.filtered_ledger_invoices();

    let mut filter_bar = row![
        text_input(
            "Search invoice number, client, or date...",
            &app.ledger_search
        )
        .on_input(Message::LedgerSearchChanged)
        .style(input_style)
        .size(12)
        .width(Length::Fixed(280.0)),
        button(text("All Status").size(11))
            .padding([4, 8])
            .style(subtle_button(app.ledger_status_filter.is_none()))
            .on_press(Message::LedgerStatusFilterChanged(None)),
        button(text("Finalized").size(11))
            .padding([4, 8])
            .style(subtle_button(
                app.ledger_status_filter == Some(InvoiceStatus::Finalized)
            ))
            .on_press(Message::LedgerStatusFilterChanged(Some(
                InvoiceStatus::Finalized
            ))),
        button(text("Draft").size(11))
            .padding([4, 8])
            .style(subtle_button(
                app.ledger_status_filter == Some(InvoiceStatus::Draft)
            ))
            .on_press(Message::LedgerStatusFilterChanged(Some(
                InvoiceStatus::Draft
            ))),
        Space::new().width(8),
        button(text("All Modes").size(11))
            .padding([4, 8])
            .style(subtle_button(app.ledger_mode_filter.is_none()))
            .on_press(Message::LedgerModeFilterChanged(None)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for mode in ALL_OUTPUT_MODES {
        let short = match mode {
            OutputMode::ZugferdEn16931 => "ZUGFeRD",
            OutputMode::XRechnungXml => "XRechnung XML",
            OutputMode::ZugferdXRechnung => "ZUGFeRD XR",
        };
        filter_bar = filter_bar.push(
            button(text(short).size(11))
                .padding([4, 8])
                .style(subtle_button(app.ledger_mode_filter == Some(mode)))
                .on_press(Message::LedgerModeFilterChanged(Some(mode))),
        );
    }

    let mut table = column![
        container(
            row![
                text("NUMBER")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("ISSUE DATE")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("CLIENT")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("MODE")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("GROSS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("STATUS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("ACTIONS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    if filtered.is_empty() {
        table = table.push(
            container(
                text("No invoices match the current filter.")
                    .size(12)
                    .color(MUTED),
            )
            .padding(14)
            .width(Length::Fill)
            .style(surface_style),
        );
    } else {
        for inv in filtered {
            let num = inv
                .invoice_number
                .clone()
                .unwrap_or_else(|| format!("Draft #{}", inv.id));
            let client_name = app
                .clients
                .iter()
                .find(|c| c.id == inv.client_id)
                .map(|c| c.name.as_str())
                .unwrap_or("-");
            let status_pill = match inv.status {
                InvoiceStatus::Finalized => pill("Finalized", PillTone::Ok),
                InvoiceStatus::Draft => pill("Draft", PillTone::Warn),
            };
            let selected = app.selected_ledger_invoice_id == Some(inv.id);

            table = table.push(
                container(
                    row![
                        text(num).size(12).width(Length::FillPortion(2)),
                        text(inv.issue_date.to_string())
                            .size(12)
                            .width(Length::FillPortion(2)),
                        text(client_name).size(12).width(Length::FillPortion(3)),
                        text(output_mode_label(inv.output_mode))
                            .size(11)
                            .width(Length::FillPortion(2)),
                        text(App::format_eur_minor(inv.gross_minor))
                            .size(12)
                            .width(Length::FillPortion(2)),
                        container(status_pill).width(Length::FillPortion(2)),
                        row![
                            button(text("Preview").size(11))
                                .padding([3, 7])
                                .style(subtle_button(selected))
                                .on_press(Message::LedgerSelectInvoice(inv.id)),
                            button(text("OS Viewer").size(11))
                                .padding([3, 7])
                                .style(subtle_button(false))
                                .on_press(Message::LedgerOpenInOsViewer(inv.id)),
                            button(text("Re-export").size(11))
                                .padding([3, 7])
                                .style(subtle_button(false))
                                .on_press(Message::LedgerReexport(inv.id)),
                        ]
                        .spacing(4)
                        .width(Length::FillPortion(3)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(if selected {
                    surface2_style
                } else {
                    surface_style
                }),
            );
        }
    }

    let left_list = scrollable(
        container(column![filter_bar, table].spacing(12).width(Length::Fill))
            .padding(16)
            .width(Length::Fill),
    )
    .width(Length::FillPortion(3))
    .height(Length::Fill);

    if app.selected_ledger_invoice_id.is_none() {
        return left_list.into();
    }

    let right_preview = view_ledger_preview_pane(app);
    row![
        left_list,
        container(right_preview)
            .width(Length::FillPortion(2))
            .height(Length::Fill)
            .style(canvas_shell_style),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_ledger_preview_pane(app: &App) -> Element<'_, Message> {
    let badge = match &app.ledger_preview {
        Some(lp) => {
            let tone = match &lp.source {
                LedgerPreviewSource::OriginalPdfHayro(_) => PillTone::Ok,
                LedgerPreviewSource::SnapshotFallbackTypst { .. } => PillTone::Warn,
                LedgerPreviewSource::XmlSnapshotTypst => PillTone::Info,
            };
            pill(lp.source.badge_label(), tone)
        }
        None => pill("No Preview", PillTone::Neutral),
    };

    let page_count = app
        .ledger_preview
        .as_ref()
        .map(|p| p.pages.len())
        .unwrap_or(0);
    let current_page = app
        .ledger_preview
        .as_ref()
        .and_then(|p| p.pages.get(app.ledger_preview_page))
        .cloned();

    let mut bar = row![
        badge,
        Space::new().width(Length::Fill),
        button(text("Reset").size(11))
            .padding([3, 7])
            .style(subtle_button(false))
            .on_press(Message::LedgerPreviewReset),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if page_count > 1 {
        let mut prev = button(text("<").size(11))
            .padding([3, 7])
            .style(subtle_button(false));
        if app.ledger_preview_page > 0 {
            prev = prev.on_press(Message::LedgerPreviewPageSelect(
                app.ledger_preview_page - 1,
            ));
        }
        let mut next = button(text(">").size(11))
            .padding([3, 7])
            .style(subtle_button(false));
        if app.ledger_preview_page + 1 < page_count {
            next = next.on_press(Message::LedgerPreviewPageSelect(
                app.ledger_preview_page + 1,
            ));
        }
        bar = bar
            .push(prev)
            .push(text(format!("{}/{}", app.ledger_preview_page + 1, page_count)).size(11))
            .push(next);
    }

    let mut col = column![
        container(bar)
            .width(Length::Fill)
            .padding([7, 10])
            .style(topbar_style),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    if let Some(lp) = &app.ledger_preview
        && let LedgerPreviewSource::SnapshotFallbackTypst {
            missing_path: Some(p),
        } = &lp.source
    {
        col = col.push(
            container(
                text(format!(
                    "Original PDF missing at '{p}'. Showing deterministic typst-render from stored InvoiceSnapshot."
                ))
                .size(11)
                .color(MUTED),
            )
            .width(Length::Fill)
            .padding([5, 10])
            .style(topbar_style),
        );
    }

    if let Some(err) = &app.ledger_preview_error {
        col = col.push(
            container(text(err.as_str()).size(12))
                .padding(14)
                .width(Length::Fill),
        );
    } else {
        col = col.push(
            Canvas::new(PreviewCanvas {
                page: current_page,
                zoom: app.ledger_zoom,
                pan: app.ledger_pan,
                din_overlay: false,
                letter_form: LetterForm::B,
                on_zoom: Message::LedgerPreviewZoomChanged,
                on_pan: Message::LedgerPreviewPanChanged,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        );
    }

    col.into()
}
