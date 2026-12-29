use erechnung_core::domain::*;
use erechnung_render::InvoiceDocument;
use jiff::civil::date;
use rust_decimal::Decimal;

pub struct Fixture {
    pub name: &'static str,
    pub invoice: Invoice,
    pub seller: SellerProfile,
    pub bank_account: BankAccount,
    pub client: Client,
    pub layout: LayoutPreset,
}

impl Fixture {
    pub fn document(&self) -> InvoiceDocument<'_> {
        InvoiceDocument {
            invoice: &self.invoice,
            seller: &self.seller,
            bank_account: &self.bank_account,
            client: &self.client,
            layout: &self.layout,
        }
    }
}

fn dec(raw: &str) -> Decimal {
    raw.parse().unwrap()
}

pub fn line(id: usize, name: &str, quantity: &str, price: &str, category: TaxCategory, rate: &str) -> LineItem {
    LineItem {
        id: id as i64,
        sort_order: id as i32,
        line_id: id.to_string(),
        name: name.to_string(),
        description: None,
        quantity: dec(quantity),
        unit_code: "HUR".to_string(),
        net_unit_price: dec(price),
        base_quantity: Decimal::ONE,
        tax_category: category,
        vat_rate: dec(rate),
        allowances_charges: vec![],
        service_period_start: None,
        service_period_end: None,
    }
}

fn fixture(name: &'static str, output_mode: OutputMode, line_items: Vec<LineItem>) -> Fixture {
    let electronic_address = Some(ElectronicAddress::email("max@mustermann.de"));
    Fixture {
        name,
        invoice: Invoice {
            id: 1,
            seller_id: 1,
            bank_account_id: 1,
            client_id: 1,
            layout_preset_id: 1,
            output_mode,
            status: InvoiceStatus::Finalized,
            prefix: "RE".to_string(),
            invoice_number: Some("RE-2026-001".to_string()),
            type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
            currency_code: CURRENCY_EUR.to_string(),
            issue_date: date(2026, 12, 29),
            due_date: date(2027, 1, 28),
            service_period_start: Some(date(2026, 12, 1)),
            service_period_end: Some(date(2026, 12, 31)),
            buyer_reference: None,
            buyer_order_reference: Some("PO-2026-77".to_string()),
            contract_reference: None,
            payment_term_days: 30,
            payment_term_text: Some("Zahlbar innerhalb von 30 Tagen ohne Abzug.".to_string()),
            skonto: None,
            prepaid_minor: 0,
            notes: vec![InvoiceNote {
                content: "Vielen Dank für Ihren Auftrag.".to_string(),
                subject_code: None,
            }],
            line_items,
            document_allowances_charges: vec![],
            net_minor: 0,
            vat_minor: 0,
            gross_minor: 0,
            due_payable_minor: 0,
            output_path: None,
            sha256: None,
            template_version: "1.0.0".to_string(),
            created_at: "2026-12-29T18:00:00Z".to_string(),
            finalized_at: Some("2026-12-29T18:00:00Z".to_string()),
        },
        seller: SellerProfile {
            id: 1,
            name: "Max Mustermann Softwareentwicklung".to_string(),
            subtitle: Some("Beratung & Entwicklung".to_string()),
            address: PostalAddress {
                street: "Musterstraße 1".to_string(),
                additional_line: None,
                postal_code: "10115".to_string(),
                city: "Berlin".to_string(),
                country_code: "DE".to_string(),
            },
            vat_id: Some("DE123456789".to_string()),
            tax_number: Some("12/345/67890".to_string()),
            contact: Some(SellerContact {
                name: "Max Mustermann".to_string(),
                phone: "+49 30 1234567".to_string(),
                email: "max@mustermann.de".to_string(),
            }),
            electronic_address,
            is_default: true,
        },
        bank_account: BankAccount {
            id: 1,
            seller_id: 1,
            bank_name: "Beispielbank AG".to_string(),
            account_holder: "Max Mustermann".to_string(),
            iban: "DE89370400440532013000".to_string(),
            bic: Some("COBADEFFXXX".to_string()),
            is_default: true,
        },
        client: Client {
            id: 1,
            name: "Beispiel Auftraggeber GmbH".to_string(),
            address: PostalAddress {
                street: "Kundenweg 42".to_string(),
                additional_line: Some("Abteilung Einkauf".to_string()),
                postal_code: "80331".to_string(),
                city: "München".to_string(),
                country_code: "DE".to_string(),
            },
            vat_id: None,
            leitweg_id: None,
            electronic_address: Some(ElectronicAddress::email("rechnung@beispiel.de")),
            default_unit_price: None,
            default_tax_category: TaxCategory::Standard,
            default_vat_rate: dec("19"),
            default_payment_term_days: 30,
            archived_at: None,
        },
        layout: LayoutPreset::default(),
    }
}

fn for_public_sector(mut fixture: Fixture) -> Fixture {
    let leitweg_id = "991-1234512345-06".to_string();
    fixture.invoice.buyer_reference = Some(leitweg_id.clone());
    fixture.client.name = "Stadt Musterstadt".to_string();
    fixture.client.electronic_address = Some(ElectronicAddress::leitweg_id(leitweg_id.clone()));
    fixture.client.leitweg_id = Some(leitweg_id);
    fixture
}

pub fn b2b_19() -> Fixture {
    fixture(
        "01-b2b-19",
        OutputMode::ZugferdEn16931,
        vec![line(1, "Softwareentwicklung", "10", "109.00", TaxCategory::Standard, "19")],
    )
}

pub fn hybrid_xrechnung() -> Fixture {
    let mut fixture = for_public_sector(fixture(
        "06-zugferd-xrechnung",
        OutputMode::ZugferdXRechnung,
        vec![line(1, "IT-Beratung", "16", "120.00", TaxCategory::Standard, "19")],
    ));
    fixture.invoice.skonto = Some(SkontoTerm {
        days: 14,
        percent: dec("2"),
        basis_amount: None,
    });
    fixture
}

/// The six e-invoice scenarios validated in CI.
pub fn matrix() -> Vec<Fixture> {
    let mut multi_vat = fixture(
        "02-multi-vat",
        OutputMode::ZugferdEn16931,
        vec![
            line(1, "Workshop", "8", "150.00", TaxCategory::Standard, "19"),
            line(2, "Fachbuch", "3", "24.95", TaxCategory::Standard, "7"),
        ],
    );
    multi_vat.layout.letter_form = LetterForm::A;
    multi_vat.invoice.line_items[1].unit_code = "H87".to_string();
    multi_vat.invoice.line_items[0].allowances_charges = vec![AllowanceCharge {
        kind: AllowanceChargeKind::Allowance,
        calculation_percent: None,
        basis_amount: None,
        actual_amount: dec("50.00"),
        reason_code: None,
        reason: Some("Treuerabatt".to_string()),
        tax_category: None,
        vat_rate: None,
    }];
    multi_vat.invoice.prepaid_minor = 20_000;

    let kleinunternehmer = {
        let mut fixture = fixture(
            "03-kleinunternehmer",
            OutputMode::ZugferdEn16931,
            vec![line(1, "Fotografie", "5", "80.00", TaxCategory::ExemptKleinunternehmer, "0")],
        );
        fixture.seller.vat_id = None;
        fixture
    };

    let mut reverse_charge = fixture(
        "04-reverse-charge",
        OutputMode::ZugferdEn16931,
        vec![line(1, "Cloud-Migration", "20", "130.00", TaxCategory::ReverseCharge, "0")],
    );
    reverse_charge.client.name = "Alpen Handels GmbH".to_string();
    reverse_charge.client.address.postal_code = "1010".to_string();
    reverse_charge.client.address.city = "Wien".to_string();
    reverse_charge.client.address.country_code = "AT".to_string();
    reverse_charge.client.vat_id = Some("ATU12345678".to_string());

    let standalone = for_public_sector(fixture(
        "05-xrechnung",
        OutputMode::XRechnungXml,
        vec![line(1, "Schulung", "6", "95.50", TaxCategory::Standard, "19")],
    ));

    vec![
        b2b_19(),
        multi_vat,
        kleinunternehmer,
        reverse_charge,
        standalone,
        hybrid_xrechnung(),
    ]
}
