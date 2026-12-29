//! `Clients & Sellers` tab: dense tables + create/edit forms for `SellerProfile`,
//! `BankAccount`, `Client`, and `InvoiceTemplate`.

use iced::widget::{
    Space, button, checkbox, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::state::{
    ALL_OUTPUT_MODES, ALL_TAX_CATEGORIES, App, BankField, ClientField, Message, PartiesSubTab,
    SellerField, TemplateField,
};
use crate::style::{
    MUTED, PillTone, danger_button, input_style, primary_button, subtle_button, surface_style,
    surface2_style,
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
    let sub_tabs = [
        (
            PartiesSubTab::Clients,
            format!("Clients ({})", app.clients.len()),
        ),
        (
            PartiesSubTab::Sellers,
            format!("Sellers ({})", app.sellers.len()),
        ),
        (
            PartiesSubTab::BankAccounts,
            format!("Bank Accounts ({})", app.banks.len()),
        ),
        (
            PartiesSubTab::Templates,
            format!("Templates ({})", app.templates.len()),
        ),
    ];

    let mut sub_bar = row![].spacing(6).align_y(Alignment::Center);
    for (tab, label) in sub_tabs {
        sub_bar = sub_bar.push(
            button(text(label).size(12))
                .padding([5, 11])
                .style(subtle_button(app.parties_sub_tab == tab))
                .on_press(Message::SelectPartiesSubTab(tab)),
        );
    }

    let body = match app.parties_sub_tab {
        PartiesSubTab::Clients => view_clients(app),
        PartiesSubTab::Sellers => view_sellers(app),
        PartiesSubTab::BankAccounts => view_banks(app),
        PartiesSubTab::Templates => view_templates(app),
    };

    scrollable(
        container(column![sub_bar, body].spacing(14).width(Length::Fill))
            .padding(20)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_clients(app: &App) -> Element<'_, Message> {
    let mut table = column![
        container(
            row![
                text("CLIENT NAME")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("LOCATION")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("VAT / LEITWEG-ID")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("DEFAULTS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("ACTIONS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    if app.clients.is_empty() {
        table = table.push(
            container(
                text("No Clients stored yet. Create one below.")
                    .size(12)
                    .color(MUTED),
            )
            .padding(12)
            .width(Length::Fill)
            .style(surface_style),
        );
    } else {
        for client in &app.clients {
            let tax_ref = match (&client.vat_id, &client.leitweg_id) {
                (Some(v), Some(l)) => format!("{v} / {l}"),
                (Some(v), None) => v.clone(),
                (None, Some(l)) => format!("Leitweg: {l}"),
                (None, None) => "-".to_string(),
            };
            table = table.push(
                container(
                    row![
                        text(&client.name).size(12).width(Length::FillPortion(3)),
                        text(format!(
                            "{} {}, {}",
                            client.address.postal_code,
                            client.address.city,
                            client.address.country_code
                        ))
                        .size(12)
                        .width(Length::FillPortion(2)),
                        text(tax_ref).size(12).width(Length::FillPortion(3)),
                        text(format!(
                            "{} {}% / {}d",
                            client.default_tax_category.code(),
                            client.default_vat_rate,
                            client.default_payment_term_days
                        ))
                        .size(12)
                        .width(Length::FillPortion(2)),
                        row![
                            button(text("Edit").size(11))
                                .padding([3, 8])
                                .style(subtle_button(false))
                                .on_press(Message::EditClient(Some(client.id))),
                            button(text("Archive").size(11))
                                .padding([3, 8])
                                .style(danger_button)
                                .on_press(Message::ArchiveClient(client.id)),
                        ]
                        .spacing(4)
                        .width(Length::FillPortion(2)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(surface_style),
            );
        }
    }

    let f = &app.client_form;
    let form_title = if f.editing_id.is_some() {
        "EDIT CLIENT"
    } else {
        "NEW CLIENT"
    };
    let form = container(
        column![
            row![
                section_heading(form_title),
                Space::new().width(Length::Fill),
                button(text("Clear Form").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::EditClient(None)),
            ]
            .align_y(Alignment::Center),
            row![
                text_input("Client name*", &f.name)
                    .on_input(|v| Message::UpdateClientForm(ClientField::Name(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
                text_input("Street*", &f.street)
                    .on_input(|v| Message::UpdateClientForm(ClientField::Street(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8),
            row![
                text_input("Postal Code*", &f.postal_code)
                    .on_input(|v| Message::UpdateClientForm(ClientField::PostalCode(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("City*", &f.city)
                    .on_input(|v| Message::UpdateClientForm(ClientField::City(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
                text_input("Country (DE)*", &f.country_code)
                    .on_input(|v| Message::UpdateClientForm(ClientField::CountryCode(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                text_input("Buyer VAT ID (BT-48)", &f.vat_id)
                    .on_input(|v| Message::UpdateClientForm(ClientField::VatId(v)))
                    .style(input_style)
                    .size(12),
                text_input("Leitweg-ID (BT-10, B2G)", &f.leitweg_id)
                    .on_input(|v| Message::UpdateClientForm(ClientField::LeitwegId(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            row![
                text_input("EAS Scheme (EM / 0204)", &f.electronic_scheme)
                    .on_input(|v| Message::UpdateClientForm(ClientField::ElectronicScheme(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Electronic Address (BT-49)", &f.electronic_value)
                    .on_input(|v| Message::UpdateClientForm(ClientField::ElectronicValue(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(8),
            row![
                text_input("Default Price EUR", &f.default_unit_price)
                    .on_input(|v| Message::UpdateClientForm(ClientField::DefaultUnitPrice(v)))
                    .style(input_style)
                    .size(12),
                pick_list(
                    ALL_TAX_CATEGORIES.as_slice(),
                    Some(f.default_tax_category),
                    |c| Message::UpdateClientForm(ClientField::DefaultTaxCategory(c))
                ),
                text_input("Default VAT %", &f.default_vat_rate)
                    .on_input(|v| Message::UpdateClientForm(ClientField::DefaultVatRate(v)))
                    .style(input_style)
                    .size(12),
                text_input("Terms (days)", &f.default_payment_term_days)
                    .on_input(|v| Message::UpdateClientForm(ClientField::DefaultPaymentTermDays(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            button(text("Save Client").size(12))
                .padding([6, 14])
                .style(primary_button)
                .on_press(Message::SaveClient),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    column![table, form].spacing(14).into()
}

fn view_sellers(app: &App) -> Element<'_, Message> {
    let mut table = column![
        container(
            row![
                text("SELLER NAME")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("ADDRESS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("TAX / VAT ID")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("CONTACT (BG-6)")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("ACTION")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    if app.sellers.is_empty() {
        table = table.push(
            container(
                text("No SellerProfiles yet. Create one below.")
                    .size(12)
                    .color(MUTED),
            )
            .padding(12)
            .width(Length::Fill)
            .style(surface_style),
        );
    } else {
        for s in &app.sellers {
            let tax = s
                .vat_id
                .as_deref()
                .or(s.tax_number.as_deref())
                .unwrap_or("-");
            let contact = s
                .contact
                .as_ref()
                .map(|c| format!("{} ({})", c.name, c.email))
                .unwrap_or_else(|| "-".to_string());
            table = table.push(
                container(
                    row![
                        row![
                            text(&s.name).size(12),
                            if s.is_default {
                                pill("Default", PillTone::Info)
                            } else {
                                Space::new().width(0).into()
                            },
                        ]
                        .spacing(6)
                        .width(Length::FillPortion(3)),
                        text(format!(
                            "{}, {} {} {}",
                            s.address.street,
                            s.address.postal_code,
                            s.address.city,
                            s.address.country_code
                        ))
                        .size(12)
                        .width(Length::FillPortion(3)),
                        text(tax).size(12).width(Length::FillPortion(2)),
                        text(contact).size(12).width(Length::FillPortion(2)),
                        button(text("Edit").size(11))
                            .padding([3, 8])
                            .style(subtle_button(false))
                            .on_press(Message::EditSeller(Some(s.id)))
                            .width(Length::FillPortion(1)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(surface_style),
            );
        }
    }

    let f = &app.seller_form;
    let form_title = if f.editing_id.is_some() {
        "EDIT SELLER PROFILE"
    } else {
        "NEW SELLER PROFILE"
    };
    let form = container(
        column![
            row![
                section_heading(form_title),
                Space::new().width(Length::Fill),
                button(text("Clear Form").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::EditSeller(None)),
            ]
            .align_y(Alignment::Center),
            row![
                text_input("Seller legal name*", &f.name)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::Name(v)))
                    .style(input_style)
                    .size(12),
                text_input("Subtitle (optional)", &f.subtitle)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::Subtitle(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            row![
                text_input("Street*", &f.street)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::Street(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(3)),
                text_input("Postal*", &f.postal_code)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::PostalCode(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("City*", &f.city)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::City(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
                text_input("Country*", &f.country_code)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::CountryCode(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                text_input("USt-IdNr. (BT-31)", &f.vat_id)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::VatId(v)))
                    .style(input_style)
                    .size(12),
                text_input("Steuernummer (BT-32)", &f.tax_number)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::TaxNumber(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            row![
                text_input("Contact Name (BT-41)", &f.contact_name)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::ContactName(v)))
                    .style(input_style)
                    .size(12),
                text_input("Contact Phone (BT-42)", &f.contact_phone)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::ContactPhone(v)))
                    .style(input_style)
                    .size(12),
                text_input("Contact Email (BT-43)", &f.contact_email)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::ContactEmail(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            row![
                text_input("EAS Scheme (EM)", &f.electronic_scheme)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::ElectronicScheme(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Electronic Address (BT-34)", &f.electronic_value)
                    .on_input(|v| Message::UpdateSellerForm(SellerField::ElectronicValue(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(8),
            row![
                checkbox(f.is_default)
                    .label("Default SellerProfile")
                    .on_toggle(|v| Message::UpdateSellerForm(SellerField::IsDefault(v)))
                    .size(15)
                    .text_size(12),
                Space::new().width(Length::Fill),
                button(text("Save SellerProfile").size(12))
                    .padding([6, 14])
                    .style(primary_button)
                    .on_press(Message::SaveSeller),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    column![table, form].spacing(14).into()
}

fn view_banks(app: &App) -> Element<'_, Message> {
    let seller_opts: Vec<NamedId> = app
        .sellers
        .iter()
        .map(|s| NamedId {
            id: s.id,
            label: s.name.clone(),
        })
        .collect();
    let sel_seller = app
        .bank_form
        .seller_id
        .and_then(|id| seller_opts.iter().find(|o| o.id == id).cloned());

    let mut table = column![
        container(
            row![
                text("SELLER")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("BANK NAME")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("HOLDER")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("IBAN / BIC")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("ACTION")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    for bank in &app.banks {
        let seller_name = app
            .sellers
            .iter()
            .find(|s| s.id == bank.seller_id)
            .map(|s| s.name.as_str())
            .unwrap_or("-");
        let iban_bic = match &bank.bic {
            Some(bic) => format!("{} ({bic})", bank.iban),
            None => bank.iban.clone(),
        };
        table = table.push(
            container(
                row![
                    text(seller_name).size(12).width(Length::FillPortion(2)),
                    text(&bank.bank_name).size(12).width(Length::FillPortion(2)),
                    text(&bank.account_holder)
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text(iban_bic).size(12).width(Length::FillPortion(3)),
                    button(text("Edit").size(11))
                        .padding([3, 8])
                        .style(subtle_button(false))
                        .on_press(Message::EditBank(Some(bank.id)))
                        .width(Length::FillPortion(1)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([7, 10])
            .width(Length::Fill)
            .style(surface_style),
        );
    }

    let f = &app.bank_form;
    let form = container(
        column![
            row![
                section_heading(if f.editing_id.is_some() {
                    "EDIT BANK ACCOUNT"
                } else {
                    "NEW BANK ACCOUNT"
                }),
                Space::new().width(Length::Fill),
                button(text("Clear Form").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::EditBank(None)),
            ]
            .align_y(Alignment::Center),
            pick_list(seller_opts, sel_seller, |n| {
                Message::UpdateBankForm(BankField::SellerId(n.id))
            })
            .placeholder("Select SellerProfile...")
            .width(Length::Fill),
            row![
                text_input("Bank Name*", &f.bank_name)
                    .on_input(|v| Message::UpdateBankForm(BankField::BankName(v)))
                    .style(input_style)
                    .size(12),
                text_input("Account Holder*", &f.account_holder)
                    .on_input(|v| Message::UpdateBankForm(BankField::AccountHolder(v)))
                    .style(input_style)
                    .size(12),
            ]
            .spacing(8),
            row![
                text_input("SEPA IBAN* (e.g. DE89370400440532013000)", &f.iban)
                    .on_input(|v| Message::UpdateBankForm(BankField::Iban(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(3)),
                text_input("BIC (optional)", &f.bic)
                    .on_input(|v| Message::UpdateBankForm(BankField::Bic(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                checkbox(f.is_default)
                    .label("Default BankAccount for Seller")
                    .on_toggle(|v| Message::UpdateBankForm(BankField::IsDefault(v)))
                    .size(15)
                    .text_size(12),
                Space::new().width(Length::Fill),
                button(text("Save BankAccount").size(12))
                    .padding([6, 14])
                    .style(primary_button)
                    .on_press(Message::SaveBank),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    column![table, form].spacing(14).into()
}

fn view_templates(app: &App) -> Element<'_, Message> {
    let seller_opts: Vec<NamedId> = app
        .sellers
        .iter()
        .map(|s| NamedId {
            id: s.id,
            label: s.name.clone(),
        })
        .collect();
    let bank_opts: Vec<NamedId> = app
        .banks
        .iter()
        .map(|b| NamedId {
            id: b.id,
            label: format!("{} ({})", b.bank_name, b.iban),
        })
        .collect();
    let client_opts: Vec<NamedId> = app
        .clients
        .iter()
        .map(|c| NamedId {
            id: c.id,
            label: c.name.clone(),
        })
        .collect();
    let layout_opts: Vec<NamedId> = app
        .layout_presets
        .iter()
        .map(|p| NamedId {
            id: p.id,
            label: p.name.clone(),
        })
        .collect();

    let mut table = column![
        container(
            row![
                text("TEMPLATE NAME")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("CLIENT")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("OUTPUT MODE")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("PREFIX / TERMS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("ACTIONS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    for tpl in &app.templates {
        let client_name = app
            .clients
            .iter()
            .find(|c| c.id == tpl.client_id)
            .map(|c| c.name.as_str())
            .unwrap_or("-");
        table = table.push(
            container(
                row![
                    text(&tpl.name).size(12).width(Length::FillPortion(3)),
                    text(client_name).size(12).width(Length::FillPortion(2)),
                    text(output_mode_label(tpl.output_mode))
                        .size(12)
                        .width(Length::FillPortion(2)),
                    text(format!("{} / {}d", tpl.prefix, tpl.payment_term_days))
                        .size(12)
                        .width(Length::FillPortion(2)),
                    row![
                        button(text("Edit").size(11))
                            .padding([3, 8])
                            .style(subtle_button(false))
                            .on_press(Message::EditTemplate(Some(tpl.id))),
                        button(text("Compose").size(11))
                            .padding([3, 8])
                            .style(subtle_button(false))
                            .on_press(Message::LoadFromTemplate(tpl.id)),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([7, 10])
            .width(Length::Fill)
            .style(surface_style),
        );
    }

    let f = &app.template_form;
    let form = container(
        column![
            row![
                section_heading(if f.editing_id.is_some() {
                    "EDIT INVOICE TEMPLATE"
                } else {
                    "NEW INVOICE TEMPLATE"
                }),
                Space::new().width(Length::Fill),
                button(text("Clear Form").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::EditTemplate(None)),
            ]
            .align_y(Alignment::Center),
            row![
                text_input("Template name*", &f.name)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::Name(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
                pick_list(ALL_OUTPUT_MODES.as_slice(), Some(f.output_mode), |m| {
                    Message::UpdateTemplateForm(TemplateField::OutputMode(m))
                })
                .width(Length::FillPortion(1)),
                text_input("Prefix", &f.prefix)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::Prefix(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Terms (d)", &f.payment_term_days)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::PaymentTermDays(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                pick_list(
                    seller_opts.clone(),
                    f.seller_id
                        .and_then(|id| seller_opts.iter().find(|o| o.id == id).cloned()),
                    |n| Message::UpdateTemplateForm(TemplateField::SellerId(n.id))
                )
                .placeholder("SellerProfile...")
                .width(Length::FillPortion(1)),
                pick_list(
                    bank_opts.clone(),
                    f.bank_account_id
                        .and_then(|id| bank_opts.iter().find(|o| o.id == id).cloned()),
                    |n| Message::UpdateTemplateForm(TemplateField::BankAccountId(n.id))
                )
                .placeholder("BankAccount...")
                .width(Length::FillPortion(1)),
                pick_list(
                    client_opts.clone(),
                    f.client_id
                        .and_then(|id| client_opts.iter().find(|o| o.id == id).cloned()),
                    |n| Message::UpdateTemplateForm(TemplateField::ClientId(n.id))
                )
                .placeholder("Client...")
                .width(Length::FillPortion(1)),
                pick_list(
                    layout_opts.clone(),
                    f.layout_preset_id
                        .and_then(|id| layout_opts.iter().find(|o| o.id == id).cloned()),
                    |n| Message::UpdateTemplateForm(TemplateField::LayoutPresetId(n.id))
                )
                .placeholder("LayoutPreset...")
                .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            text_input(
                "Buyer Reference / Leitweg-ID (optional)",
                &f.buyer_reference
            )
            .on_input(|v| Message::UpdateTemplateForm(TemplateField::BuyerReference(v)))
            .style(input_style)
            .size(12),
            row![
                text_input(
                    "Default line item ({period}, {month}, {year})",
                    &f.line_name_template
                )
                .on_input(|v| Message::UpdateTemplateForm(TemplateField::LineNameTemplate(v)))
                .style(input_style)
                .size(12)
                .width(Length::FillPortion(3)),
                text_input("Qty", &f.line_quantity)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::LineQuantity(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Unit", &f.line_unit_code)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::LineUnitCode(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Net Price", &f.line_unit_price)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::LineUnitPrice(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                pick_list(
                    ALL_TAX_CATEGORIES.as_slice(),
                    Some(f.line_tax_category),
                    |c| Message::UpdateTemplateForm(TemplateField::LineTaxCategory(c))
                )
                .width(Length::FillPortion(1)),
                text_input("VAT %", &f.line_vat_rate)
                    .on_input(|v| Message::UpdateTemplateForm(TemplateField::LineVatRate(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            button(text("Save InvoiceTemplate").size(12))
                .padding([6, 14])
                .style(primary_button)
                .on_press(Message::SaveTemplate),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    column![table, form].spacing(14).into()
}
