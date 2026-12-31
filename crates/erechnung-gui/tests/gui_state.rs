use std::path::PathBuf;

use erechnung_core::domain::{
    AllowanceChargeKind, BankAccount, BatchScheduleKind, Client, ElectronicAddress, InvoiceStatus,
    LayoutPreset, LetterForm, OutputMode, PostalAddress, SellerContact, SellerProfile, TaxCategory,
};
use erechnung_core::storage::{AppPaths, Database};
use erechnung_gui::layout_bounds::{clamp_layout_preset, set_column_pct};
use erechnung_gui::ledger_preview::LedgerPreviewSource;
use erechnung_gui::preview::{ZOOM_MAX, ZOOM_MIN};
use erechnung_gui::state::{
    ActiveTab, App, BatchFormField, DocAllowanceField, InspectorTab, LineField, Message,
    TemplateField,
};
use erechnung_gui::style::PillTone;
use erechnung_render::validate_layout;
use iced::{Color, Vector};
use rust_decimal::Decimal;
use tempfile::TempDir;

fn test_paths(dir: &TempDir) -> AppPaths {
    AppPaths {
        database_path: dir.path().join("erechnung.db"),
        config_path: dir.path().join("config.toml"),
        default_output_dir: dir.path().join("out"),
        cache_dir: dir.path().join("cache"),
        log_level: "info".to_string(),
    }
}

fn seed_parties(db: &mut Database, with_xrechnung_fields: bool) -> (i64, i64, i64) {
    let seller = SellerProfile {
        id: 0,
        name: "Muster Studio GmbH".to_string(),
        subtitle: Some("Software Engineering".to_string()),
        address: PostalAddress {
            street: "Hauptstr. 1".to_string(),
            additional_line: None,
            postal_code: "10115".to_string(),
            city: "Berlin".to_string(),
            country_code: "DE".to_string(),
        },
        vat_id: Some("DE123456789".to_string()),
        tax_number: None,
        contact: if with_xrechnung_fields {
            Some(SellerContact {
                name: "Max Mustermann".to_string(),
                phone: "+49 30 123456".to_string(),
                email: "billing@muster.de".to_string(),
            })
        } else {
            None
        },
        electronic_address: if with_xrechnung_fields {
            Some(ElectronicAddress::email("billing@muster.de"))
        } else {
            None
        },
        is_default: true,
    };
    let seller_id = db.create_seller_profile(&seller).unwrap();

    let bank = BankAccount {
        id: 0,
        seller_id,
        bank_name: "Musterbank".to_string(),
        account_holder: "Muster Studio GmbH".to_string(),
        iban: "DE89370400440532013000".to_string(),
        bic: Some("COBADEFFXXX".to_string()),
        is_default: true,
    };
    let bank_id = db.create_bank_account(&bank).unwrap();

    let client = Client {
        id: 0,
        name: "Beispiel AG".to_string(),
        address: PostalAddress {
            street: "Kundenweg 5".to_string(),
            additional_line: None,
            postal_code: "80331".to_string(),
            city: "Muenchen".to_string(),
            country_code: "DE".to_string(),
        },
        vat_id: Some("DE987654321".to_string()),
        leitweg_id: if with_xrechnung_fields {
            Some("04011000-12345-67".to_string())
        } else {
            None
        },
        electronic_address: if with_xrechnung_fields {
            Some(ElectronicAddress::email("ap@beispiel.de"))
        } else {
            None
        },
        default_unit_price: Some(Decimal::from(120)),
        default_tax_category: TaxCategory::Standard,
        default_vat_rate: Decimal::from(19),
        default_payment_term_days: 14,
        archived_at: None,
    };
    let client_id = db.create_client(&client).unwrap();

    (seller_id, bank_id, client_id)
}

#[test]
fn elm_update_transitions_and_totals() {
    let tmp = TempDir::new().unwrap();
    let mut db = Database::open_in_memory().unwrap();
    seed_parties(&mut db, true);

    let mut app = App::new_with_db(db, test_paths(&tmp), false);
    assert_eq!(app.active_tab, ActiveTab::Compose);
    assert!(!app.inspector_collapsed);

    // Navigation & inspector transitions
    let _ = app.update(Message::ToggleInspector);
    assert!(app.inspector_collapsed);
    let _ = app.update(Message::SelectInspectorTab(InspectorTab::Din5008Layout));
    assert!(!app.inspector_collapsed);
    assert_eq!(app.inspector_tab, InspectorTab::Din5008Layout);
    let _ = app.update(Message::SelectTab(ActiveTab::Ledger));
    assert_eq!(app.active_tab, ActiveTab::Ledger);
    let _ = app.update(Message::SelectTab(ActiveTab::Compose));

    // Preview zoom/pan clamping and reset
    let _ = app.update(Message::PreviewZoomChanged(10.0));
    assert_eq!(app.preview_zoom, ZOOM_MAX);
    let _ = app.update(Message::PreviewZoomChanged(0.01));
    assert_eq!(app.preview_zoom, ZOOM_MIN);
    let _ = app.update(Message::PreviewPanChanged(Vector::new(42.0, -18.0)));
    assert_eq!(app.preview_pan, Vector::new(42.0, -18.0));
    let _ = app.update(Message::PreviewResetView);
    assert_eq!(app.preview_zoom, 1.0);
    assert_eq!(app.preview_pan, Vector::ZERO);

    // Line items, VAT category auto-zeroing, and document allowances
    let _ = app.update(Message::UpdateLineItem(
        0,
        LineField::Quantity("2".to_string()),
    ));
    let _ = app.update(Message::UpdateLineItem(
        0,
        LineField::NetUnitPrice("100.00".to_string()),
    ));
    assert_eq!(app.draft.net_minor, 20_000);
    assert_eq!(app.draft.vat_minor, 3_800);
    assert_eq!(app.draft.gross_minor, 23_800);

    // Add document-level discount of 50.00 EUR @ 19%
    let _ = app.update(Message::AddDocAllowance(AllowanceChargeKind::Allowance));
    let _ = app.update(Message::UpdateDocAllowance(
        0,
        DocAllowanceField::Amount("50.00".to_string()),
    ));
    assert_eq!(app.draft.net_minor, 15_000);
    assert_eq!(app.draft.vat_minor, 2_850);
    assert_eq!(app.draft.gross_minor, 17_850);

    // Switching line category to ExemptKleinunternehmer zeroes VAT rate automatically
    let _ = app.update(Message::UpdateLineItem(
        0,
        LineField::TaxCategory(TaxCategory::ExemptKleinunternehmer),
    ));
    assert_eq!(app.line_inputs[0].vat_rate, "0");
}

#[test]
fn mode_gated_en16931_and_xrechnung_diagnostics() {
    let tmp = TempDir::new().unwrap();
    let mut db = Database::open_in_memory().unwrap();
    // Seed WITHOUT XRechnung-only fields (no SellerContact, no electronic addresses, no Leitweg-ID)
    seed_parties(&mut db, false);

    let mut app = App::new_with_db(db, test_paths(&tmp), false);

    // Valid in ZUGFeRD EN 16931 mode
    assert_eq!(app.draft.output_mode, OutputMode::ZugferdEn16931);
    assert!(
        app.validation.is_valid(),
        "expected valid EN 16931 draft, got: {}",
        app.validation.summary()
    );

    // Switching to XRechnungXml immediately surfaces XRechnung 3.0 CIUS errors
    let _ = app.update(Message::SetOutputMode(OutputMode::XRechnungXml));
    assert!(!app.validation.is_valid());
    let rule_ids: Vec<&str> = app
        .validation
        .issues
        .iter()
        .map(|i| i.rule_id.as_str())
        .collect();
    assert!(
        rule_ids.contains(&"BR-DE-15"),
        "missing BR-DE-15 in {rule_ids:?}"
    );
    assert!(
        rule_ids.contains(&"PEPPOL-EN16931-R020"),
        "missing PEPPOL-EN16931-R020 in {rule_ids:?}"
    );
    assert!(
        rule_ids.contains(&"PEPPOL-EN16931-R010"),
        "missing PEPPOL-EN16931-R010 in {rule_ids:?}"
    );
    assert!(
        rule_ids.contains(&"BR-DE-2"),
        "missing BR-DE-2 in {rule_ids:?}"
    );

    // Switching to ZugferdXRechnung also enforces XRechnung rules
    let _ = app.update(Message::SetOutputMode(OutputMode::ZugferdXRechnung));
    assert!(!app.validation.is_valid());

    // Switching back to ZugferdEn16931 clears XRechnung-only errors
    let _ = app.update(Message::SetOutputMode(OutputMode::ZugferdEn16931));
    assert!(app.validation.is_valid());
}

#[test]
fn din5008_layout_guardrails_and_column_rebalance() {
    let tmp = TempDir::new().unwrap();
    let mut db = Database::open_in_memory().unwrap();
    seed_parties(&mut db, true);

    let mut app = App::new_with_db(db, test_paths(&tmp), false);

    // Extreme values are clamped to DIN 5008 bounds
    let _ = app.update(Message::SetMarginTop(99.0));
    assert_eq!(app.layout_draft.margin_top_mm, Decimal::from(27));
    let _ = app.update(Message::SetMarginTop(1.0));
    assert_eq!(app.layout_draft.margin_top_mm, Decimal::from(10));

    let _ = app.update(Message::SetMarginLeft(5.0));
    assert_eq!(app.layout_draft.margin_left_mm, Decimal::from(20));

    let _ = app.update(Message::SetFontSize(6.0));
    assert_eq!(app.layout_draft.font_size_pt, Decimal::new(85, 1));
    let _ = app.update(Message::SetFontSize(18.0));
    assert_eq!(app.layout_draft.font_size_pt, Decimal::from(11));

    // Form B allows logo up to 38 mm; switching to Form A clamps logo to 20 mm
    let _ = app.update(Message::SetLetterForm(LetterForm::B));
    let _ = app.update(Message::SetLogoMaxHeight(35.0));
    assert_eq!(app.layout_draft.logo_max_height_mm, Decimal::from(35));

    let _ = app.update(Message::SetLetterForm(LetterForm::A));
    assert_eq!(app.layout_draft.logo_max_height_mm, Decimal::from(20));

    // Column rebalancing always keeps every column >= 10 and sum == 100
    let rebalanced = set_column_pct([52, 14, 16, 18], 1, 45);
    assert!(rebalanced.iter().all(|&p| p >= 10));
    assert_eq!(rebalanced.iter().map(|&p| u32::from(p)).sum::<u32>(), 100);

    let _ = app.update(Message::SetColumnPct(0, 80));
    assert_eq!(app.layout_draft.col_description_pct, 70);
    assert_eq!(
        u32::from(app.layout_draft.col_description_pct)
            + u32::from(app.layout_draft.col_quantity_pct)
            + u32::from(app.layout_draft.col_unit_price_pct)
            + u32::from(app.layout_draft.col_total_pct),
        100
    );

    // Invalid hex color triggers DIN-5008 validation error; ColorPicker submission fixes it
    let _ = app.update(Message::SetAccentColorHex("not-a-color".to_string()));
    assert!(app.layout_error.is_some());
    assert!(!app.validation.is_valid());

    let _ = app.update(Message::SubmitColorPicker(Color::from_rgb8(
        0x1D, 0x4E, 0xD8,
    )));
    assert_eq!(app.layout_draft.accent_color_hex, "#1D4ED8");
    assert!(app.layout_error.is_none());
    assert!(validate_layout(&app.layout_draft).is_ok());

    // Direct clamp_layout_preset on a broken preset always yields a valid layout
    let mut broken = LayoutPreset {
        margin_top_mm: Decimal::from(100),
        font_size_pt: Decimal::from(2),
        letter_form: LetterForm::A,
        logo_max_height_mm: Decimal::from(99),
        col_description_pct: 5,
        col_quantity_pct: 5,
        col_unit_price_pct: 5,
        col_total_pct: 5,
        accent_color_hex: "bad".to_string(),
        ..LayoutPreset::default()
    };
    clamp_layout_preset(&mut broken);
    assert!(validate_layout(&broken).is_ok());
}

#[test]
fn ledger_preview_uses_hayro_for_original_pdf_and_falls_back_to_snapshot() {
    let tmp = TempDir::new().unwrap();
    let paths = test_paths(&tmp);
    let mut db = Database::open(&paths.database_path).unwrap();
    seed_parties(&mut db, true);

    let mut app = App::new_with_db(db, paths, false);
    let _ = app.update(Message::FinalizeAndExport);
    assert_eq!(app.invoices.len(), 1);
    let inv = app.invoices[0].clone();
    assert_eq!(inv.status, InvoiceStatus::Finalized);
    let pdf_path = PathBuf::from(inv.output_path.as_deref().expect("output_path recorded"));
    assert!(pdf_path.is_file(), "exported PDF must exist on disk");

    // 1. Original PDF exists -> hayro path
    let _ = app.update(Message::LedgerSelectInvoice(inv.id));
    let lp = app.ledger_preview.as_ref().expect("ledger preview loaded");
    assert_eq!(
        lp.source,
        LedgerPreviewSource::OriginalPdfHayro(pdf_path.clone())
    );
    assert!(!lp.source.is_fallback());
    assert!(!lp.pages.is_empty());

    // 2. Remove original PDF -> deterministic typst-render fallback from immutable InvoiceSnapshot
    std::fs::remove_file(&pdf_path).unwrap();
    let _ = app.update(Message::LedgerSelectInvoice(inv.id));
    let lp_fallback = app
        .ledger_preview
        .as_ref()
        .expect("snapshot fallback preview loaded");
    assert!(lp_fallback.source.is_fallback());
    assert_eq!(
        lp_fallback.source,
        LedgerPreviewSource::SnapshotFallbackTypst {
            missing_path: inv.output_path.clone()
        }
    );
    assert!(!lp_fallback.pages.is_empty());

    // 3. XRechnungXml invoice -> XmlSnapshotTypst preview
    let _ = app.update(Message::SetOutputMode(OutputMode::XRechnungXml));
    let _ = app.update(Message::FinalizeAndExport);
    let xml_inv = app
        .invoices
        .iter()
        .find(|i| i.output_mode == OutputMode::XRechnungXml)
        .expect("xml invoice created")
        .clone();
    let _ = app.update(Message::LedgerSelectInvoice(xml_inv.id));
    let lp_xml = app.ledger_preview.as_ref().expect("xml snapshot preview");
    assert_eq!(lp_xml.source, LedgerPreviewSource::XmlSnapshotTypst);
    assert!(!lp_xml.pages.is_empty());
}

#[test]
fn batch_dry_run_and_run_now_and_external_data_version_polling() {
    let tmp = TempDir::new().unwrap();
    let paths = test_paths(&tmp);
    let mut db = Database::open(&paths.database_path).unwrap();
    let (seller_id, bank_id, client_id) = seed_parties(&mut db, true);

    let mut app = App::new_with_db(db, paths.clone(), false);
    let layout_id = app.layout_presets[0].id;

    // Create InvoiceTemplate via Elm messages
    let _ = app.update(Message::UpdateTemplateForm(TemplateField::Name(
        "Monthly Retainer".to_string(),
    )));
    let _ = app.update(Message::UpdateTemplateForm(TemplateField::SellerId(
        seller_id,
    )));
    let _ = app.update(Message::UpdateTemplateForm(TemplateField::BankAccountId(
        bank_id,
    )));
    let _ = app.update(Message::UpdateTemplateForm(TemplateField::ClientId(
        client_id,
    )));
    let _ = app.update(Message::UpdateTemplateForm(TemplateField::LayoutPresetId(
        layout_id,
    )));
    let _ = app.update(Message::SaveTemplate);
    assert_eq!(app.templates.len(), 1);
    let tpl_id = app.templates[0].id;

    // Loading a template from Parties switches directly to Compose & Preview
    let _ = app.update(Message::SelectTab(ActiveTab::Parties));
    assert_eq!(app.active_tab, ActiveTab::Parties);
    let _ = app.update(Message::LoadFromTemplate(tpl_id));
    assert_eq!(app.active_tab, ActiveTab::Compose);

    // Create BatchJob via Elm messages
    let _ = app.update(Message::UpdateBatchJobForm(BatchFormField::Name(
        "Retainer Monthly Job".to_string(),
    )));
    let _ = app.update(Message::UpdateBatchJobForm(BatchFormField::TemplateId(
        tpl_id,
    )));
    let _ = app.update(Message::UpdateBatchJobForm(BatchFormField::ScheduleKind(
        BatchScheduleKind::Monthly,
    )));
    let _ = app.update(Message::SaveBatchJob);
    assert_eq!(app.batch_jobs.len(), 1);
    let job_id = app.batch_jobs[0].id;

    // Dry Run validates without allocating sequence numbers or creating invoices
    let _ = app.update(Message::SetBatchPeriodKey("2026-12".to_string()));
    let _ = app.update(Message::DryRunBatchJob(job_id));
    let dry = app.last_batch_report.as_ref().unwrap();
    assert!(dry.dry_run && dry.ok, "dry run failed: {}", dry.summary);
    assert!(app.invoices.is_empty());

    // Run Now executes, exports PDF, and records BatchRun
    let _ = app.update(Message::RunBatchJobNow(job_id));
    let run = app.last_batch_report.as_ref().unwrap();
    assert!(!run.dry_run && run.ok, "run now failed: {}", run.summary);
    assert_eq!(app.invoices.len(), 1);
    assert!(app.latest_batch_runs.contains_key(&job_id));

    // Re-running same period without force is skipped with a non-error Warn banner
    let _ = app.update(Message::RunBatchJobNow(job_id));
    let skipped = app.last_batch_report.as_ref().unwrap();
    assert!(!skipped.ok && skipped.skipped);
    assert_eq!(app.status_banner.as_ref().unwrap().0, PillTone::Warn);

    // Simulate an external CLI write on a separate connection -> PRAGMA data_version increments
    let mut external_db = Database::open(&paths.database_path).unwrap();
    let _ = external_db
        .create_client(&Client {
            id: 0,
            name: "CLI Created Client".to_string(),
            address: PostalAddress {
                street: "CLI Str. 9".to_string(),
                additional_line: None,
                postal_code: "20095".to_string(),
                city: "Hamburg".to_string(),
                country_code: "DE".to_string(),
            },
            vat_id: None,
            leitweg_id: None,
            electronic_address: None,
            default_unit_price: None,
            default_tax_category: TaxCategory::Standard,
            default_vat_rate: Decimal::from(19),
            default_payment_term_days: 14,
            archived_at: None,
        })
        .unwrap();

    let prev_syncs = app.external_sync_count;
    let _ = app.update(Message::PollDataVersion);
    assert_eq!(app.external_sync_count, prev_syncs + 1);
    assert!(app.clients.iter().any(|c| c.name == "CLI Created Client"));
}
