//! `Compose & Preview` tab: centered A4 DIN 5008 zoom/pan canvas + collapsible right inspector
//! (`Invoice Data` and `DIN 5008 Layout`).

use erechnung_core::domain::validation::ValidationSeverity;
use erechnung_core::domain::{AllowanceChargeKind, LetterForm};
use iced::widget::{
    Canvas, Space, button, checkbox, column, container, pick_list, row, scrollable, slider, text,
    text_input,
};
use iced::{Alignment, Element, Length};
use iced_aw::ColorPicker;
use rust_decimal::prelude::ToPrimitive;

use crate::layout_bounds::{
    FONT_SIZE_MAX_PT, FONT_SIZE_MIN_PT, LOGO_HEIGHT_MIN_MM, MARGIN_BOTTOM_MAX_MM,
    MARGIN_BOTTOM_MIN_MM, MARGIN_LEFT_MAX_MM, MARGIN_LEFT_MIN_MM, MARGIN_RIGHT_MAX_MM,
    MARGIN_RIGHT_MIN_MM, MARGIN_TOP_MAX_MM, MARGIN_TOP_MIN_MM, max_logo_height_mm,
};
use crate::preview::PreviewCanvas;
use crate::state::{
    ALL_LETTER_FORMS, ALL_OUTPUT_MODES, ALL_TAX_CATEGORIES, App, DocAllowanceField, InspectorTab,
    LineField, Message,
};
use crate::style::{
    MUTED, PillTone, canvas_shell_style, danger_button, input_style, subtle_button, surface_style,
    surface2_style, topbar_style,
};
use crate::views::{output_mode_label, pill, section_heading};

#[derive(Debug, Clone, PartialEq, Eq)]
struct NamedId {
    id: i64,
    label: String,
}

impl std::fmt::Display for NamedId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let preview_pane = view_preview_pane(app);

    if app.inspector_collapsed {
        return preview_pane;
    }

    let inspector = view_inspector(app);

    row![
        container(preview_pane)
            .width(Length::Fill)
            .height(Length::Fill),
        container(inspector)
            .width(Length::Fixed(390.0))
            .height(Length::Fill)
            .style(topbar_style),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_preview_pane(app: &App) -> Element<'_, Message> {
    let total_pages = app.preview_pages.len();
    let current_page = app.preview_pages.get(app.preview_page_index).cloned();

    let mut page_controls = row![].spacing(4).align_y(Alignment::Center);
    if total_pages > 0 {
        let mut prev_btn = button(text("<").size(12))
            .padding([3, 7])
            .style(subtle_button(false));
        if app.preview_page_index > 0 {
            prev_btn = prev_btn.on_press(Message::PreviewPageSelect(app.preview_page_index - 1));
        }
        let mut next_btn = button(text(">").size(12))
            .padding([3, 7])
            .style(subtle_button(false));
        if app.preview_page_index + 1 < total_pages {
            next_btn = next_btn.on_press(Message::PreviewPageSelect(app.preview_page_index + 1));
        }
        page_controls = page_controls
            .push(prev_btn)
            .push(
                text(format!(
                    "Page {} / {}",
                    app.preview_page_index + 1,
                    total_pages
                ))
                .size(12),
            )
            .push(next_btn);
    } else {
        page_controls = page_controls.push(text("No pages").size(12).color(MUTED));
    }

    let diag_badge = if app.validation.is_valid() {
        let warn_cnt = app.validation.warning_count();
        if warn_cnt > 0 {
            pill(format!("Valid ({warn_cnt} warning)"), PillTone::Warn)
        } else {
            pill(
                format!("{} Valid", output_mode_label(app.draft.output_mode)),
                PillTone::Ok,
            )
        }
    } else {
        pill(
            format!("{} error(s)", app.validation.error_count()),
            PillTone::Err,
        )
    };

    let toolbar = container(
        row![
            button(text("-").size(12))
                .padding([3, 8])
                .style(subtle_button(false))
                .on_press(Message::PreviewZoomOut),
            text(format!("{}%", (app.preview_zoom * 100.0).round() as i32)).size(12),
            button(text("+").size(12))
                .padding([3, 8])
                .style(subtle_button(false))
                .on_press(Message::PreviewZoomIn),
            button(text("Reset").size(11))
                .padding([3, 8])
                .style(subtle_button(false))
                .on_press(Message::PreviewResetView),
            Space::new().width(10),
            page_controls,
            Space::new().width(10),
            checkbox(app.din_overlay)
                .label("DIN 5008 Overlay (85x45 mm)")
                .on_toggle(Message::ToggleDinOverlay)
                .size(15)
                .text_size(12),
            Space::new().width(Length::Fill),
            diag_badge,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 12])
    .style(topbar_style);

    let canvas_widget = Canvas::new(PreviewCanvas {
        page: current_page,
        zoom: app.preview_zoom,
        pan: app.preview_pan,
        din_overlay: app.din_overlay,
        letter_form: app.layout_draft.letter_form,
        on_zoom: Message::PreviewZoomChanged,
        on_pan: Message::PreviewPanChanged,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let mut pane = column![toolbar, canvas_widget]
        .width(Length::Fill)
        .height(Length::Fill);

    // Live diagnostics strip at the bottom of the preview pane whenever errors/warnings exist
    if !app.validation.issues.is_empty() || app.preview_error.is_some() {
        let mut diag_col = column![].spacing(3);
        if let Some(err) = &app.preview_error {
            diag_col = diag_col.push(
                row![pill("RENDER", PillTone::Err), text(err.as_str()).size(11),]
                    .spacing(6)
                    .align_y(Alignment::Center),
            );
        }
        for issue in app.validation.issues.iter().take(6) {
            let tone = match issue.severity {
                ValidationSeverity::Error => PillTone::Err,
                ValidationSeverity::Warning => PillTone::Warn,
            };
            diag_col = diag_col.push(
                row![
                    pill(&issue.rule_id, tone),
                    text(format!("{}: {}", issue.field, issue.message)).size(11),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        if app.validation.issues.len() > 6 {
            diag_col = diag_col.push(
                text(format!(
                    "...and {} more diagnostic(s)",
                    app.validation.issues.len() - 6
                ))
                .size(11)
                .color(MUTED),
            );
        }
        pane = pane.push(
            container(diag_col)
                .width(Length::Fill)
                .padding([8, 12])
                .style(topbar_style),
        );
    }

    container(pane)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(canvas_shell_style)
        .into()
}

fn view_inspector(app: &App) -> Element<'_, Message> {
    let header = container(
        row![
            button(text("Invoice Data").size(12))
                .padding([5, 10])
                .style(subtle_button(
                    app.inspector_tab == InspectorTab::InvoiceData
                ))
                .on_press(Message::SelectInspectorTab(InspectorTab::InvoiceData)),
            button(text("DIN 5008 Layout").size(12))
                .padding([5, 10])
                .style(subtle_button(
                    app.inspector_tab == InspectorTab::Din5008Layout
                ))
                .on_press(Message::SelectInspectorTab(InspectorTab::Din5008Layout)),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding([7, 12])
    .style(topbar_style);

    let body = match app.inspector_tab {
        InspectorTab::InvoiceData => view_invoice_data_form(app),
        InspectorTab::Din5008Layout => view_layout_form(app),
    };

    column![
        header,
        scrollable(container(body).padding(12).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_invoice_data_form(app: &App) -> Element<'_, Message> {
    let seller_opts: Vec<NamedId> = app
        .sellers
        .iter()
        .map(|s| NamedId {
            id: s.id,
            label: s.name.clone(),
        })
        .collect();
    let sel_seller = seller_opts
        .iter()
        .find(|o| o.id == app.draft.seller_id)
        .cloned();

    let bank_opts: Vec<NamedId> = app
        .banks_for_seller(app.draft.seller_id)
        .into_iter()
        .map(|b| NamedId {
            id: b.id,
            label: format!("{} ({})", b.bank_name, b.iban),
        })
        .collect();
    let sel_bank = bank_opts
        .iter()
        .find(|o| o.id == app.draft.bank_account_id)
        .cloned();

    let client_opts: Vec<NamedId> = app
        .clients
        .iter()
        .map(|c| NamedId {
            id: c.id,
            label: c.name.clone(),
        })
        .collect();
    let sel_client = client_opts
        .iter()
        .find(|o| o.id == app.draft.client_id)
        .cloned();

    let tpl_opts: Vec<NamedId> = app
        .templates
        .iter()
        .map(|t| NamedId {
            id: t.id,
            label: t.name.clone(),
        })
        .collect();

    let mut col = column![
        section_heading("OUTPUT MODE & TEMPLATE"),
        pick_list(
            ALL_OUTPUT_MODES.as_slice(),
            Some(app.draft.output_mode),
            Message::SetOutputMode
        )
        .width(Length::Fill),
    ]
    .spacing(8);

    if !tpl_opts.is_empty() {
        col = col.push(
            pick_list(tpl_opts, None::<NamedId>, |n| {
                Message::LoadFromTemplate(n.id)
            })
            .placeholder("Load from InvoiceTemplate...")
            .width(Length::Fill),
        );
    }

    col = col
        .push(section_heading("PARTIES"))
        .push(text("SellerProfile").size(11).color(MUTED))
        .push(
            pick_list(seller_opts, sel_seller, |n| Message::SelectSeller(n.id))
                .placeholder("Select SellerProfile...")
                .width(Length::Fill),
        )
        .push(text("BankAccount (SEPA)").size(11).color(MUTED))
        .push(
            pick_list(bank_opts, sel_bank, |n| Message::SelectBankAccount(n.id))
                .placeholder("Select BankAccount...")
                .width(Length::Fill),
        )
        .push(text("Client").size(11).color(MUTED))
        .push(
            pick_list(client_opts, sel_client, |n| Message::SelectClient(n.id))
                .placeholder("Select Client...")
                .width(Length::Fill),
        )
        .push(section_heading("DATES & REFERENCES"))
        .push(
            row![
                column![
                    text("Prefix").size(11).color(MUTED),
                    text_input("RE", &app.draft.prefix)
                        .on_input(Message::SetPrefix)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("Terms (days)").size(11).color(MUTED),
                    text_input("14", &app.payment_term_days_str)
                        .on_input(Message::SetPaymentTermDays)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
            ]
            .spacing(8),
        )
        .push(
            row![
                column![
                    text("Issue Date").size(11).color(MUTED),
                    text_input("YYYY-MM-DD", &app.issue_date_str)
                        .on_input(Message::SetIssueDate)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("Due Date").size(11).color(MUTED),
                    text_input("YYYY-MM-DD", &app.due_date_str)
                        .on_input(Message::SetDueDate)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
            ]
            .spacing(8),
        )
        .push(
            row![
                column![
                    text("Service Start").size(11).color(MUTED),
                    text_input("YYYY-MM-DD", &app.service_start_str)
                        .on_input(Message::SetServiceStart)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
                column![
                    text("Service End").size(11).color(MUTED),
                    text_input("YYYY-MM-DD", &app.service_end_str)
                        .on_input(Message::SetServiceEnd)
                        .style(input_style)
                        .size(12),
                ]
                .spacing(3)
                .width(Length::FillPortion(1)),
            ]
            .spacing(8),
        )
        .push(
            text("Buyer Reference / Leitweg-ID (BT-10)")
                .size(11)
                .color(MUTED),
        )
        .push(
            text_input(
                "04011000-12345-67 (mandatory for XRechnung)",
                app.draft.buyer_reference.as_deref().unwrap_or(""),
            )
            .on_input(Message::SetBuyerReference)
            .style(input_style)
            .size(12),
        )
        .push(text("Order Reference (BT-13)").size(11).color(MUTED))
        .push(
            text_input(
                "PO-2026-001",
                app.draft.buyer_order_reference.as_deref().unwrap_or(""),
            )
            .on_input(Message::SetOrderReference)
            .style(input_style)
            .size(12),
        )
        .push(section_heading("LINE ITEMS"));

    for (idx, line) in app.line_inputs.iter().enumerate() {
        let mut header_row = row![
            text(format!("Line #{}", idx + 1)).size(12),
            Space::new().width(Length::Fill),
        ]
        .align_y(Alignment::Center);
        if app.line_inputs.len() > 1 {
            header_row = header_row.push(
                button(text("Remove").size(11))
                    .padding([2, 6])
                    .style(danger_button)
                    .on_press(Message::RemoveLineItem(idx)),
            );
        }

        let card = container(
            column![
                header_row,
                text_input("Item name (BT-153)", &line.name)
                    .on_input(move |v| Message::UpdateLineItem(idx, LineField::Name(v)))
                    .style(input_style)
                    .size(12),
                text_input("Description (BT-154, optional)", &line.description)
                    .on_input(move |v| Message::UpdateLineItem(idx, LineField::Description(v)))
                    .style(input_style)
                    .size(11),
                row![
                    text_input("Qty", &line.quantity)
                        .on_input(move |v| Message::UpdateLineItem(idx, LineField::Quantity(v)))
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Unit", &line.unit_code)
                        .on_input(move |v| Message::UpdateLineItem(idx, LineField::UnitCode(v)))
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text_input("Net Price", &line.net_unit_price)
                        .on_input(move |v| {
                            Message::UpdateLineItem(idx, LineField::NetUnitPrice(v))
                        })
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(3)),
                ]
                .spacing(6),
                row![
                    pick_list(
                        ALL_TAX_CATEGORIES.as_slice(),
                        Some(line.tax_category),
                        move |cat| Message::UpdateLineItem(idx, LineField::TaxCategory(cat))
                    )
                    .width(Length::FillPortion(2)),
                    text_input("VAT %", &line.vat_rate)
                        .on_input(move |v| Message::UpdateLineItem(idx, LineField::VatRate(v)))
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(6),
                row![
                    text_input("Line discount EUR", &line.discount_amount)
                        .on_input(move |v| {
                            Message::UpdateLineItem(idx, LineField::DiscountAmount(v))
                        })
                        .style(input_style)
                        .size(11)
                        .width(Length::FillPortion(1)),
                    text_input("Discount reason", &line.discount_reason)
                        .on_input(move |v| {
                            Message::UpdateLineItem(idx, LineField::DiscountReason(v))
                        })
                        .style(input_style)
                        .size(11)
                        .width(Length::FillPortion(2)),
                ]
                .spacing(6),
                row![
                    text_input("Line charge EUR", &line.charge_amount)
                        .on_input(move |v| {
                            Message::UpdateLineItem(idx, LineField::ChargeAmount(v))
                        })
                        .style(input_style)
                        .size(11)
                        .width(Length::FillPortion(1)),
                    text_input("Charge reason", &line.charge_reason)
                        .on_input(move |v| {
                            Message::UpdateLineItem(idx, LineField::ChargeReason(v))
                        })
                        .style(input_style)
                        .size(11)
                        .width(Length::FillPortion(2)),
                ]
                .spacing(6),
            ]
            .spacing(6),
        )
        .padding(8)
        .width(Length::Fill)
        .style(surface2_style);

        col = col.push(card);
    }

    col = col.push(
        button(text("+ Add LineItem").size(12))
            .padding([5, 10])
            .style(subtle_button(false))
            .on_press(Message::AddLineItem),
    );

    // Document-level allowances & charges
    col = col.push(section_heading("DOCUMENT DISCOUNTS & CHARGES"));
    for (idx, ac) in app.doc_allowance_inputs.iter().enumerate() {
        let kind_label = match ac.kind {
            AllowanceChargeKind::Allowance => "Discount (BG-20)",
            AllowanceChargeKind::Charge => "Charge (BG-21)",
        };
        let card = container(
            column![
                row![
                    text(kind_label).size(11),
                    Space::new().width(Length::Fill),
                    button(text("Remove").size(11))
                        .padding([2, 6])
                        .style(danger_button)
                        .on_press(Message::RemoveDocAllowance(idx)),
                ]
                .align_y(Alignment::Center),
                row![
                    text_input("Amount EUR", &ac.amount)
                        .on_input(move |v| {
                            Message::UpdateDocAllowance(idx, DocAllowanceField::Amount(v))
                        })
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(2)),
                    pick_list(
                        ALL_TAX_CATEGORIES.as_slice(),
                        Some(ac.tax_category),
                        move |cat| {
                            Message::UpdateDocAllowance(idx, DocAllowanceField::TaxCategory(cat))
                        }
                    )
                    .width(Length::FillPortion(1)),
                    text_input("VAT %", &ac.vat_rate)
                        .on_input(move |v| {
                            Message::UpdateDocAllowance(idx, DocAllowanceField::VatRate(v))
                        })
                        .style(input_style)
                        .size(12)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(6),
                text_input("Reason (mandatory)", &ac.reason)
                    .on_input(move |v| {
                        Message::UpdateDocAllowance(idx, DocAllowanceField::Reason(v))
                    })
                    .style(input_style)
                    .size(11),
            ]
            .spacing(5),
        )
        .padding(8)
        .width(Length::Fill)
        .style(surface2_style);
        col = col.push(card);
    }

    col = col.push(
        row![
            button(text("+ Doc Discount").size(11))
                .padding([4, 8])
                .style(subtle_button(false))
                .on_press(Message::AddDocAllowance(AllowanceChargeKind::Allowance)),
            button(text("+ Doc Charge").size(11))
                .padding([4, 8])
                .style(subtle_button(false))
                .on_press(Message::AddDocAllowance(AllowanceChargeKind::Charge)),
        ]
        .spacing(6),
    );

    // Skonto & Payment Terms
    col = col
        .push(section_heading("PAYMENT TERMS & SKONTO (BR-DE-18)"))
        .push(
            text_input(
                "Payment terms text",
                app.draft.payment_term_text.as_deref().unwrap_or(""),
            )
            .on_input(Message::SetPaymentTermText)
            .style(input_style)
            .size(12),
        )
        .push(
            checkbox(app.skonto_enabled)
                .label("Include XRechnung BR-DE-18 Skonto")
                .on_toggle(Message::ToggleSkonto)
                .size(15)
                .text_size(12),
        );

    if app.skonto_enabled {
        col = col.push(
            row![
                text_input("Days", &app.skonto_days_str)
                    .on_input(Message::SetSkontoDays)
                    .style(input_style)
                    .size(12),
                text_input("Percent %", &app.skonto_percent_str)
                    .on_input(Message::SetSkontoPercent)
                    .style(input_style)
                    .size(12),
                text_input("Basis (opt)", &app.skonto_basis_str)
                    .on_input(Message::SetSkontoBasis)
                    .style(input_style)
                    .size(12),
            ]
            .spacing(6),
        );
    }

    col = col
        .push(text("Prepaid Amount EUR (BT-113)").size(11).color(MUTED))
        .push(
            text_input("0.00", &app.prepaid_str)
                .on_input(Message::SetPrepaidAmount)
                .style(input_style)
                .size(12),
        )
        .push(section_heading("TOTALS SUMMARY"))
        .push(
            container(
                column![
                    row![
                        text("Net Total").size(12).color(MUTED),
                        Space::new().width(Length::Fill),
                        text(App::format_eur_minor(app.draft.net_minor)).size(12),
                    ],
                    row![
                        text("VAT Total").size(12).color(MUTED),
                        Space::new().width(Length::Fill),
                        text(App::format_eur_minor(app.draft.vat_minor)).size(12),
                    ],
                    row![
                        text("Gross Total").size(13),
                        Space::new().width(Length::Fill),
                        text(App::format_eur_minor(app.draft.gross_minor)).size(13),
                    ],
                    row![
                        text("Due Payable").size(12).color(MUTED),
                        Space::new().width(Length::Fill),
                        text(App::format_eur_minor(app.draft.due_payable_minor)).size(12),
                    ],
                ]
                .spacing(4),
            )
            .padding(10)
            .width(Length::Fill)
            .style(surface_style),
        );

    col.into()
}

fn view_layout_form(app: &App) -> Element<'_, Message> {
    let layout = &app.layout_draft;
    let preset_opts: Vec<NamedId> = app
        .layout_presets
        .iter()
        .map(|p| NamedId {
            id: p.id,
            label: if p.is_default {
                format!("{} (default)", p.name)
            } else {
                p.name.clone()
            },
        })
        .collect();
    let sel_preset = preset_opts.iter().find(|p| p.id == layout.id).cloned();

    let margin_top = layout.margin_top_mm.to_f32().unwrap_or(20.0);
    let margin_bottom = layout.margin_bottom_mm.to_f32().unwrap_or(20.0);
    let margin_left = layout.margin_left_mm.to_f32().unwrap_or(25.0);
    let margin_right = layout.margin_right_mm.to_f32().unwrap_or(20.0);
    let font_size = layout.font_size_pt.to_f32().unwrap_or(10.0);
    let logo_h = layout.logo_max_height_mm.to_f32().unwrap_or(20.0);
    let logo_h_max = max_logo_height_mm(layout.letter_form);

    let color_btn = button(text("Pick Color").size(12))
        .padding([5, 10])
        .style(subtle_button(app.show_color_picker))
        .on_press(Message::OpenColorPicker);

    let color_picker_widget = ColorPicker::new(
        app.show_color_picker,
        app.accent_color(),
        color_btn,
        Message::CancelColorPicker,
        Message::SubmitColorPicker,
    );

    let form_buttons = row(ALL_LETTER_FORMS.iter().map(|&form| {
        let label = match form {
            LetterForm::A => "Form A (27 mm)",
            LetterForm::B => "Form B (45 mm)",
        };
        button(text(label).size(12))
            .padding([5, 10])
            .style(subtle_button(layout.letter_form == form))
            .on_press(Message::SetLetterForm(form))
            .into()
    }))
    .spacing(6);

    column![
        section_heading("ACTIVE LAYOUT PRESET"),
        pick_list(preset_opts, sel_preset, |n| {
            Message::SelectLayoutPreset(n.id)
        })
        .width(Length::Fill),
        button(text("Save Changes to Preset").size(12))
            .padding([5, 10])
            .style(subtle_button(false))
            .on_press(Message::SaveCurrentLayoutPreset),
        section_heading("DIN 5008 LETTER FORM"),
        form_buttons,
        checkbox(layout.show_fold_marks)
            .label("Show DIN 5008 fold & punch marks")
            .on_toggle(Message::ToggleFoldMarks)
            .size(15)
            .text_size(12),
        section_heading("BOUNDED MARGINS (MM)"),
        text(format!("Top: {margin_top:.0} mm (10..27)"))
            .size(11)
            .color(MUTED),
        slider(
            MARGIN_TOP_MIN_MM..=MARGIN_TOP_MAX_MM,
            margin_top,
            Message::SetMarginTop
        )
        .step(1.0_f32),
        text(format!("Bottom: {margin_bottom:.0} mm (10..40)"))
            .size(11)
            .color(MUTED),
        slider(
            MARGIN_BOTTOM_MIN_MM..=MARGIN_BOTTOM_MAX_MM,
            margin_bottom,
            Message::SetMarginBottom
        )
        .step(1.0_f32),
        text(format!("Left: {margin_left:.0} mm (20..30)"))
            .size(11)
            .color(MUTED),
        slider(
            MARGIN_LEFT_MIN_MM..=MARGIN_LEFT_MAX_MM,
            margin_left,
            Message::SetMarginLeft
        )
        .step(1.0_f32),
        text(format!("Right: {margin_right:.0} mm (10..30)"))
            .size(11)
            .color(MUTED),
        slider(
            MARGIN_RIGHT_MIN_MM..=MARGIN_RIGHT_MAX_MM,
            margin_right,
            Message::SetMarginRight
        )
        .step(1.0_f32),
        section_heading("TYPOGRAPHY"),
        text("Font Family").size(11).color(MUTED),
        text_input("Liberation Sans", &layout.font_family)
            .on_input(Message::SetFontFamily)
            .style(input_style)
            .size(12),
        row![
            button(text("Pick Regular TTF/OTF").size(11))
                .padding([4, 8])
                .style(subtle_button(layout.font_regular_path.is_some()))
                .on_press(Message::PickFontRegular),
            button(text("Reset Font").size(11))
                .padding([4, 8])
                .style(subtle_button(false))
                .on_press(Message::ClearFontRegular),
        ]
        .spacing(6),
        row![
            button(text("Pick Bold TTF/OTF").size(11))
                .padding([4, 8])
                .style(subtle_button(layout.font_bold_path.is_some()))
                .on_press(Message::PickFontBold),
            button(text("Clear Bold").size(11))
                .padding([4, 8])
                .style(subtle_button(false))
                .on_press(Message::ClearFontBold),
        ]
        .spacing(6),
        text(format!("Base Font Size: {font_size:.1} pt (8.5..11.0)"))
            .size(11)
            .color(MUTED),
        slider(
            FONT_SIZE_MIN_PT..=FONT_SIZE_MAX_PT,
            font_size,
            Message::SetFontSize
        )
        .step(0.5_f32),
        section_heading("ACCENT COLOR & LOGO"),
        row![
            text_input("#1F4E79", &layout.accent_color_hex)
                .on_input(Message::SetAccentColorHex)
                .style(input_style)
                .size(12)
                .width(Length::Fill),
            color_picker_widget,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            button(text("Pick Logo (PNG/SVG)").size(11))
                .padding([4, 8])
                .style(subtle_button(layout.logo_path.is_some()))
                .on_press(Message::PickLogo),
            button(text("Clear Logo").size(11))
                .padding([4, 8])
                .style(subtle_button(false))
                .on_press(Message::ClearLogo),
        ]
        .spacing(6),
        text(
            layout
                .logo_path
                .as_deref()
                .unwrap_or("No logo selected (bundled text header)")
        )
        .size(11)
        .color(MUTED),
        text(format!(
            "Logo Max Height: {logo_h:.0} mm (5..{logo_h_max:.0})"
        ))
        .size(11)
        .color(MUTED),
        slider(
            LOGO_HEIGHT_MIN_MM..=logo_h_max,
            logo_h.min(logo_h_max),
            Message::SetLogoMaxHeight
        )
        .step(1.0_f32),
        section_heading("TABLE COLUMN PROPORTIONS (SUM = 100%)"),
        text(format!("Description: {}%", layout.col_description_pct))
            .size(11)
            .color(MUTED),
        slider(10..=70, layout.col_description_pct, |v| {
            Message::SetColumnPct(0, v)
        }),
        text(format!("Quantity: {}%", layout.col_quantity_pct))
            .size(11)
            .color(MUTED),
        slider(10..=70, layout.col_quantity_pct, |v| {
            Message::SetColumnPct(1, v)
        }),
        text(format!("Unit Price: {}%", layout.col_unit_price_pct))
            .size(11)
            .color(MUTED),
        slider(10..=70, layout.col_unit_price_pct, |v| {
            Message::SetColumnPct(2, v)
        }),
        text(format!("Line Total: {}%", layout.col_total_pct))
            .size(11)
            .color(MUTED),
        slider(10..=70, layout.col_total_pct, |v| {
            Message::SetColumnPct(3, v)
        }),
        section_heading("HEADER, FOOTER & PAYMENT NOTES"),
        text_input(
            "Custom header text (optional)",
            layout.header_text.as_deref().unwrap_or("")
        )
        .on_input(Message::SetHeaderText)
        .style(input_style)
        .size(12),
        text_input(
            "Custom footer text (optional)",
            layout.footer_text.as_deref().unwrap_or("")
        )
        .on_input(Message::SetFooterText)
        .style(input_style)
        .size(12),
        text_input(
            "Payment note printed beside bank details",
            layout.payment_note.as_deref().unwrap_or("")
        )
        .on_input(Message::SetPaymentNote)
        .style(input_style)
        .size(12),
    ]
    .spacing(8)
    .into()
}
