use erechnung_core::cii::{serialize_cii_xml, serialize_cii_xml_string};
use erechnung_core::domain::*;
use erechnung_core::CoreError;
use jiff::civil::date;
use quick_xml::Reader;
use quick_xml::events::Event;
use rust_decimal::Decimal;
use std::str::FromStr;

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn sample_seller(xrechnung_ready: bool) -> SellerProfile {
    SellerProfile {
        id: 1,
        name: "Max Mustermann & Partner GmbH".to_string(),
        subtitle: Some("Softwareentwicklung".to_string()),
        address: PostalAddress {
            street: "Musterstraße 1".to_string(),
            additional_line: None,
            postal_code: "10115".to_string(),
            city: "Berlin".to_string(),
            country_code: "DE".to_string(),
        },
        vat_id: Some("DE123456789".to_string()),
        tax_number: Some("12/345/67890".to_string()),
        contact: if xrechnung_ready {
            Some(SellerContact {
                name: "Max Mustermann".to_string(),
                phone: "+49 30 1234567".to_string(),
                email: "max@mustermann.de".to_string(),
            })
        } else {
            None
        },
        electronic_address: if xrechnung_ready {
            Some(ElectronicAddress::email("max@mustermann.de"))
        } else {
            None
        },
        is_default: true,
    }
}

fn sample_bank() -> BankAccount {
    BankAccount {
        id: 1,
        seller_id: 1,
        bank_name: "Beispielbank AG".to_string(),
        account_holder: "Max Mustermann".to_string(),
        iban: "DE89370400440532013000".to_string(),
        bic: Some("COBADEFFXXX".to_string()),
        is_default: true,
    }
}

fn sample_client(xrechnung_ready: bool) -> Client {
    Client {
        id: 1,
        name: "Beispiel Auftraggeber GmbH".to_string(),
        address: PostalAddress {
            street: "Kundenweg 42".to_string(),
            additional_line: None,
            postal_code: "80331".to_string(),
            city: "München".to_string(),
            country_code: "DE".to_string(),
        },
        vat_id: Some("DE987654321".to_string()),
        leitweg_id: if xrechnung_ready {
            Some("991-1234512345-06".to_string())
        } else {
            None
        },
        electronic_address: if xrechnung_ready {
            Some(ElectronicAddress::leitweg_id("991-1234512345-06"))
        } else {
            None
        },
        default_unit_price: Some(dec("109.00")),
        default_tax_category: TaxCategory::Standard,
        default_vat_rate: dec("19"),
        default_payment_term_days: 30,
        archived_at: None,
    }
}

fn sample_invoice(mode: OutputMode) -> Invoice {
    Invoice {
        id: 1,
        seller_id: 1,
        bank_account_id: 1,
        client_id: 1,
        layout_preset_id: 1,
        output_mode: mode,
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
        contract_reference: Some("CTR-2026-01".to_string()),
        payment_term_days: 30,
        payment_term_text: Some("Zahlbar innerhalb von 30 Tagen ohne Abzug.".to_string()),
        skonto: None,
        prepaid_minor: 0,
        notes: vec![InvoiceNote {
            content: "Vielen Dank für Ihren Auftrag.".to_string(),
            subject_code: None,
        }],
        line_items: vec![LineItem {
            id: 1,
            sort_order: 0,
            line_id: "1".to_string(),
            name: "Dienstleistungen Dezember 2026".to_string(),
            description: Some("Backend-Entwicklung & Architektur".to_string()),
            quantity: dec("10"),
            unit_code: "HUR".to_string(),
            net_unit_price: dec("109.00"),
            base_quantity: Decimal::ONE,
            tax_category: TaxCategory::Standard,
            vat_rate: dec("19"),
            allowances_charges: vec![],
            service_period_start: None,
            service_period_end: None,
        }],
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
    }
}

/// Assert that `xml` is well-formed XML and contains `expected_order` substrings in strictly ascending order.
fn assert_xml_well_formed_and_ordered(xml: &str, expected_order: &[&str]) {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => panic!("Generated XML is not well-formed: {e}\n{xml}"),
        }
    }

    let mut cursor = 0usize;
    for needle in expected_order {
        let found = xml[cursor..].find(needle).unwrap_or_else(|| {
            panic!("Expected '{needle}' after byte offset {cursor} in XML:\n{xml}")
        });
        cursor += found + needle.len();
    }
}

#[test]
fn commercial_rounding_midpoint_away_from_zero() {
    assert_eq!(round_money(dec("1.005")), dec("1.01"));
    assert_eq!(round_money(dec("2.005")), dec("2.01"));
    assert_eq!(round_money(dec("-1.005")), dec("-1.01"));
    assert_eq!(decimal_to_minor(dec("109.005")).unwrap(), 10901);
    assert_eq!(minor_to_decimal(10901), dec("109.01"));
    assert_eq!(canonical_decimal_str(dec("19.0000")), "19");
    assert_eq!(canonical_decimal_str(dec("142.50")), "142.5");
}

#[test]
fn iban_phone_email_and_skonto_validators() {
    assert!(validate_iban("DE89 3704 0044 0532 0130 00"));
    assert!(!validate_iban("DE00370400440532013000"));
    assert!(!validate_iban("INVALID"));

    assert!(validate_phone_br_de_27("+49 30 123456"));
    assert!(!validate_phone_br_de_27("12"));

    assert!(validate_email_br_de_28("max@mustermann.de"));
    assert!(!validate_email_br_de_28("a@b.de"));
    assert!(!validate_email_br_de_28("max @mustermann.de"));
    assert!(!validate_email_br_de_28(".max@mustermann.de"));

    let skonto = SkontoTerm {
        days: 14,
        percent: dec("2"),
        basis_amount: None,
    };
    assert!(validate_skonto_br_de_18(&skonto).is_ok());
    assert_eq!(skonto.format_br_de_18(), "#SKONTO#TAGE=14#PROZENT=2.00#\n");

    let skonto_with_basis = SkontoTerm {
        days: 10,
        percent: dec("2.5"),
        basis_amount: Some(dec("1190.00")),
    };
    assert!(validate_skonto_br_de_18(&skonto_with_basis).is_ok());
    assert_eq!(
        skonto_with_basis.format_br_de_18(),
        "#SKONTO#TAGE=10#PROZENT=2.50#BASISBETRAG=1190.00#\n"
    );
}

#[test]
fn multi_vat_line_and_doc_allowances_charges_arithmetic() {
    let lines = vec![
        LineItem {
            id: 1,
            sort_order: 0,
            line_id: "1".to_string(),
            name: "Consulting (19%)".to_string(),
            description: None,
            quantity: dec("10"),
            unit_code: "HUR".to_string(),
            net_unit_price: dec("100.00"),
            base_quantity: Decimal::ONE,
            tax_category: TaxCategory::Standard,
            vat_rate: dec("19"),
            allowances_charges: vec![
                AllowanceCharge {
                    kind: AllowanceChargeKind::Allowance,
                    calculation_percent: Some(dec("10")),
                    basis_amount: Some(dec("1000.00")),
                    actual_amount: dec("100.00"),
                    reason_code: Some("95".to_string()),
                    reason: Some("Stammkundenrabatt".to_string()),
                    tax_category: None,
                    vat_rate: None,
                },
                AllowanceCharge {
                    kind: AllowanceChargeKind::Charge,
                    calculation_percent: None,
                    basis_amount: None,
                    actual_amount: dec("25.00"),
                    reason_code: Some("FC".to_string()),
                    reason: Some("Eilzuschlag".to_string()),
                    tax_category: None,
                    vat_rate: None,
                },
            ],
            service_period_start: None,
            service_period_end: None,
        },
        LineItem {
            id: 2,
            sort_order: 1,
            line_id: "2".to_string(),
            name: "Fachbuch (7%)".to_string(),
            description: None,
            quantity: dec("2"),
            unit_code: "H87".to_string(),
            net_unit_price: dec("50.00"),
            base_quantity: Decimal::ONE,
            tax_category: TaxCategory::Standard,
            vat_rate: dec("7"),
            allowances_charges: vec![],
            service_period_start: None,
            service_period_end: None,
        },
    ];

    let doc_ac = vec![
        AllowanceCharge {
            kind: AllowanceChargeKind::Allowance,
            calculation_percent: None,
            basis_amount: None,
            actual_amount: dec("25.00"),
            reason_code: Some("95".to_string()),
            reason: Some("Gesamtrabatt".to_string()),
            tax_category: Some(TaxCategory::Standard),
            vat_rate: Some(dec("19")),
        },
        AllowanceCharge {
            kind: AllowanceChargeKind::Charge,
            calculation_percent: None,
            basis_amount: None,
            actual_amount: dec("10.00"),
            reason_code: Some("FC".to_string()),
            reason: Some("Versand".to_string()),
            tax_category: Some(TaxCategory::Standard),
            vat_rate: Some(dec("7")),
        },
    ];

    // Line 1: 10*100 + 25 - 100 = 925.00 (19%)
    // Line 2: 2*50 = 100.00 (7%)
    // BT-106 = 1025.00, BT-107 = 25.00, BT-108 = 10.00 -> BT-109 = 1010.00
    // Bucket 7%: basis = 100 + 10 = 110.00, tax = 7.70
    // Bucket 19%: basis = 925 - 25 = 900.00, tax = 171.00
    // BT-110 = 178.70, BT-112 = 1188.70, prepaid = 188.70 -> BT-115 = 1000.00
    let totals = calculate_invoice_totals(&lines, &doc_ac, 18870).unwrap();
    assert_eq!(totals.line_total_amount, dec("1025.00"));
    assert_eq!(totals.allowance_total_amount, dec("25.00"));
    assert_eq!(totals.charge_total_amount, dec("10.00"));
    assert_eq!(totals.tax_basis_total_amount, dec("1010.00"));
    assert_eq!(totals.tax_total_amount, dec("178.70"));
    assert_eq!(totals.grand_total_amount, dec("1188.70"));
    assert_eq!(totals.due_payable_amount, dec("1000.00"));
    assert_eq!(totals.net_minor, 101000);
    assert_eq!(totals.vat_minor, 17870);
    assert_eq!(totals.gross_minor, 118870);
    assert_eq!(totals.due_payable_minor, 100000);
    assert_eq!(totals.vat_breakdowns.len(), 2);
}

#[test]
fn mode_gated_xrechnung_validation() {
    let seller = sample_seller(false);
    let bank = sample_bank();
    let client = sample_client(false);

    // Passes ZUGFeRD EN 16931 without Leitweg-ID / BG-6 / BT-34 / BT-49
    let zugferd_inv = sample_invoice(OutputMode::ZugferdEn16931);
    let report = validate_invoice(&zugferd_inv, &seller, &bank, &client);
    assert!(report.is_valid(), "unexpected errors: {}", report.summary());

    // Fails XRechnungXml and ZugferdXRechnung with exact mandatory rules
    for mode in [OutputMode::XRechnungXml, OutputMode::ZugferdXRechnung] {
        let xr_inv = sample_invoice(mode);
        let xr_report = validate_invoice(&xr_inv, &seller, &bank, &client);
        assert!(!xr_report.is_valid());
        let rule_ids: Vec<&str> = xr_report.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(rule_ids.contains(&"BR-DE-15"));
        assert!(rule_ids.contains(&"BR-DE-2"));
        assert!(rule_ids.contains(&"PEPPOL-EN16931-R010"));
        assert!(rule_ids.contains(&"PEPPOL-EN16931-R020"));
    }

    // Passes once XRechnung fields are populated
    let xr_seller = sample_seller(true);
    let xr_client = sample_client(true);
    let xr_inv = sample_invoice(OutputMode::XRechnungXml);
    let xr_report = validate_invoice(&xr_inv, &xr_seller, &bank, &xr_client);
    assert!(
        xr_report.is_valid(),
        "unexpected XRechnung errors: {}",
        xr_report.summary()
    );
}

#[test]
fn cii_xml_zugferd_en16931_multiline_mixed_vat_and_strict_xsd_order() {
    let seller = sample_seller(true);
    let bank = sample_bank();
    let client = sample_client(false);
    let mut inv = sample_invoice(OutputMode::ZugferdEn16931);
    inv.skonto = Some(SkontoTerm {
        days: 14,
        percent: dec("2"),
        basis_amount: None,
    });
    inv.prepaid_minor = 10000;
    inv.line_items.push(LineItem {
        id: 2,
        sort_order: 1,
        line_id: "2".to_string(),
        name: "Bücher <Spezial>".to_string(),
        description: None,
        quantity: dec("2"),
        unit_code: "H87".to_string(),
        net_unit_price: dec("50.00"),
        base_quantity: Decimal::ONE,
        tax_category: TaxCategory::Standard,
        vat_rate: dec("7"),
        allowances_charges: vec![],
        service_period_start: None,
        service_period_end: None,
    });
    inv.document_allowances_charges = vec![
        AllowanceCharge {
            kind: AllowanceChargeKind::Allowance,
            calculation_percent: None,
            basis_amount: None,
            actual_amount: dec("90.00"),
            reason_code: Some("95".to_string()),
            reason: Some("Treuerabatt".to_string()),
            tax_category: Some(TaxCategory::Standard),
            vat_rate: Some(dec("19")),
        },
        AllowanceCharge {
            kind: AllowanceChargeKind::Charge,
            calculation_percent: None,
            basis_amount: None,
            actual_amount: dec("10.00"),
            reason_code: Some("FC".to_string()),
            reason: Some("Versandkosten".to_string()),
            tax_category: Some(TaxCategory::Standard),
            vat_rate: Some(dec("7")),
        },
    ];

    let bytes = serialize_cii_xml(&inv, &seller, &bank, &client).unwrap();
    // UTF-8 without BOM
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    let xml = String::from_utf8(bytes).unwrap();

    // Must not emit BT-23 in ZUGFeRD EN 16931 mode
    assert!(!xml.contains("BusinessProcessSpecifiedDocumentContextParameter"));
    // XML escaping check
    assert!(xml.contains("Max Mustermann &amp; Partner GmbH"));
    assert!(xml.contains("Bücher &lt;Spezial&gt;"));
    assert!(xml.contains("#SKONTO#TAGE=14#PROZENT=2.00#"));

    // Strict CII D16B XSD sequence order
    assert_xml_well_formed_and_ordered(
        &xml,
        &[
            "<rsm:ExchangedDocumentContext>",
            "<ram:ID>urn:cen.eu:en16931:2017</ram:ID>",
            "<rsm:ExchangedDocument>",
            "<ram:ID>RE-2026-001</ram:ID>",
            "<ram:TypeCode>380</ram:TypeCode>",
            "<udt:DateTimeString format=\"102\">20261229</udt:DateTimeString>",
            "<ram:IncludedNote>",
            "<rsm:SupplyChainTradeTransaction>",
            "<ram:IncludedSupplyChainTradeLineItem>",
            "<ram:LineID>1</ram:LineID>",
            "<ram:LineID>2</ram:LineID>",
            "<ram:ApplicableHeaderTradeAgreement>",
            "<ram:SellerTradeParty>",
            "<ram:DefinedTradeContact>",
            "<ram:PostalTradeAddress>",
            "<ram:PostcodeCode>10115</ram:PostcodeCode>",
            "<ram:LineOne>Musterstraße 1</ram:LineOne>",
            "<ram:CityName>Berlin</ram:CityName>",
            "<ram:CountryID>DE</ram:CountryID>",
            "<ram:URIUniversalCommunication>",
            "<ram:SpecifiedTaxRegistration>",
            "<ram:BuyerTradeParty>",
            "<ram:BuyerOrderReferencedDocument>",
            "<ram:IssuerAssignedID>PO-2026-77</ram:IssuerAssignedID>",
            "<ram:ContractReferencedDocument>",
            "<ram:IssuerAssignedID>CTR-2026-01</ram:IssuerAssignedID>",
            "<ram:ApplicableHeaderTradeDelivery/>",
            "<ram:ApplicableHeaderTradeSettlement>",
            "<ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>",
            "<ram:SpecifiedTradeSettlementPaymentMeans>",
            "<ram:ApplicableTradeTax>",
            "<ram:BillingSpecifiedPeriod>",
            "<ram:SpecifiedTradeAllowanceCharge>",
            "<ram:ReasonCode>95</ram:ReasonCode>",
            "<ram:Reason>Treuerabatt</ram:Reason>",
            "<ram:CategoryTradeTax>",
            "<ram:SpecifiedTradePaymentTerms>",
            "<ram:Description>",
            "<ram:DueDateDateTime>",
            "<ram:SpecifiedTradeSettlementHeaderMonetarySummation>",
            "<ram:LineTotalAmount>1190.00</ram:LineTotalAmount>",
            "<ram:ChargeTotalAmount>10.00</ram:ChargeTotalAmount>",
            "<ram:AllowanceTotalAmount>90.00</ram:AllowanceTotalAmount>",
            "<ram:TaxBasisTotalAmount>1110.00</ram:TaxBasisTotalAmount>",
            "<ram:TaxTotalAmount currencyID=\"EUR\">197.70</ram:TaxTotalAmount>",
            "<ram:GrandTotalAmount>1307.70</ram:GrandTotalAmount>",
            "<ram:TotalPrepaidAmount>100.00</ram:TotalPrepaidAmount>",
            "<ram:DuePayableAmount>1207.70</ram:DuePayableAmount>",
        ],
    );
}

#[test]
fn cii_xml_kleinunternehmer_paragraph_19_ustg_and_xrechnung() {
    let mut seller = sample_seller(true);
    seller.vat_id = None; // Kleinunternehmer with Steuernummer (FC) only
    seller.tax_number = Some("12/345/67890".to_string());
    let bank = sample_bank();
    let client = sample_client(true);

    let mut inv = sample_invoice(OutputMode::XRechnungXml);
    inv.line_items[0].tax_category = TaxCategory::ExemptKleinunternehmer;
    inv.line_items[0].vat_rate = Decimal::ZERO;

    let xml = serialize_cii_xml_string(&inv, &seller, &bank, &client).unwrap();

    assert_xml_well_formed_and_ordered(
        &xml,
        &[
            "<ram:BusinessProcessSpecifiedDocumentContextParameter>",
            "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0",
            "<ram:GuidelineSpecifiedDocumentContextParameter>",
            "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0",
            "<ram:BuyerReference>991-1234512345-06</ram:BuyerReference>",
            "<ram:ID schemeID=\"FC\">12/345/67890</ram:ID>",
            "<ram:ApplicableTradeTax>",
            "<ram:CalculatedAmount>0.00</ram:CalculatedAmount>",
            "<ram:TypeCode>VAT</ram:TypeCode>",
            "<ram:ExemptionReason>Gemäß § 19 UStG wird keine Umsatzsteuer berechnet.</ram:ExemptionReason>",
            "<ram:BasisAmount>1090.00</ram:BasisAmount>",
            "<ram:CategoryCode>E</ram:CategoryCode>",
            "<ram:RateApplicablePercent>0</ram:RateApplicablePercent>",
        ],
    );
    // No ExemptionReasonCode for German §19 UStG
    assert!(!xml.contains("ExemptionReasonCode"));
}

#[test]
fn cii_xml_reverse_charge_and_missing_buyer_vat_rejected() {
    let seller = sample_seller(true);
    let bank = sample_bank();
    let mut client = sample_client(true);

    let mut inv = sample_invoice(OutputMode::ZugferdXRechnung);
    inv.line_items[0].tax_category = TaxCategory::ReverseCharge;
    inv.line_items[0].vat_rate = Decimal::ZERO;

    // Valid when both seller & buyer have VAT IDs
    let xml = serialize_cii_xml_string(&inv, &seller, &bank, &client).unwrap();
    assert_xml_well_formed_and_ordered(
        &xml,
        &[
            "<ram:CategoryCode>AE</ram:CategoryCode>",
            "<ram:ExemptionReasonCode>VATEX-EU-AE</ram:ExemptionReasonCode>",
            "<ram:RateApplicablePercent>0</ram:RateApplicablePercent>",
        ],
    );

    // Rejected when buyer VAT ID is missing (BR-AE-02)
    client.vat_id = None;
    let err = serialize_cii_xml(&inv, &seller, &bank, &client).unwrap_err();
    assert!(matches!(err, CoreError::ValidationFailed(_)));
}

#[test]
fn seller_without_vat_id_is_identified_by_tax_number() {
    let invoice = sample_invoice(OutputMode::ZugferdEn16931);
    let (bank, client) = (sample_bank(), sample_client(false));
    let mut seller = sample_seller(false);
    let xml = serialize_cii_xml_string(&invoice, &seller, &bank, &client).unwrap();
    assert!(!xml.contains("<ram:ID>12/345/67890</ram:ID>"));

    seller.vat_id = None;
    let xml = serialize_cii_xml_string(&invoice, &seller, &bank, &client).unwrap();
    assert_xml_well_formed_and_ordered(
        &xml,
        &["<ram:SellerTradeParty>", "<ram:ID>12/345/67890</ram:ID>", "<ram:Name>"],
    );
}
