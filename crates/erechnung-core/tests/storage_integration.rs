use erechnung_core::domain::*;
use erechnung_core::storage::{
    BootstrapOverrides, Database, EnvOverrides, InvoiceFilter, import_legacy_json_str,
    is_unc_path, migrations, resolve_paths,
};
use erechnung_core::CoreError;
use jiff::civil::date;
use rust_decimal::Decimal;
use std::collections::HashSet;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn seed_entities(db: &mut Database) -> (i64, i64, i64, i64) {
    let seller_id = db
        .create_seller_profile(&SellerProfile {
            id: 0,
            name: "Max Mustermann".to_string(),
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
            contact: Some(SellerContact {
                name: "Max Mustermann".to_string(),
                phone: "+49 30 123456".to_string(),
                email: "max@mustermann.de".to_string(),
            }),
            electronic_address: Some(ElectronicAddress::email("max@mustermann.de")),
            is_default: true,
        })
        .unwrap();

    let bank_id = db
        .create_bank_account(&BankAccount {
            id: 0,
            seller_id,
            bank_name: "Beispielbank AG".to_string(),
            account_holder: "Max Mustermann".to_string(),
            iban: "DE89370400440532013000".to_string(),
            bic: Some("COBADEFFXXX".to_string()),
            is_default: true,
        })
        .unwrap();

    let client_id = db
        .create_client(&Client {
            id: 0,
            name: "Beispiel Auftraggeber GmbH".to_string(),
            address: PostalAddress {
                street: "Kundenweg 42".to_string(),
                additional_line: None,
                postal_code: "80331".to_string(),
                city: "München".to_string(),
                country_code: "DE".to_string(),
            },
            vat_id: None,
            leitweg_id: Some("991-1234512345-06".to_string()),
            electronic_address: Some(ElectronicAddress::leitweg_id("991-1234512345-06")),
            default_unit_price: Some(dec("109.00")),
            default_tax_category: TaxCategory::Standard,
            default_vat_rate: dec("19"),
            default_payment_term_days: 30,
            archived_at: None,
        })
        .unwrap();

    let layout_id = db.create_layout_preset(&LayoutPreset::default()).unwrap();

    (seller_id, bank_id, client_id, layout_id)
}

#[test]
fn rusqlite_migrations_validate() {
    assert!(migrations().validate().is_ok());
}

#[test]
fn connection_bootstrap_pragmas_and_data_version() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("erechnung.db");

    let db1 = Database::open(&db_path).unwrap();
    let journal_mode: String = db1
        .connection()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    let foreign_keys: i64 = db1
        .connection()
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    let synchronous: i64 = db1
        .connection()
        .query_row("PRAGMA synchronous", [], |r| r.get(0))
        .unwrap();
    let busy_timeout: i64 = db1
        .connection()
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();

    assert_eq!(journal_mode.to_lowercase(), "wal");
    assert_eq!(foreign_keys, 1);
    assert_eq!(synchronous, 2); // FULL
    assert_eq!(busy_timeout, 5000);

    let v_before = db1.data_version().unwrap();

    // External writer (simulating CLI writing while GUI holds db1 open)
    let mut db2 = Database::open(&db_path).unwrap();
    db2.set_setting("active_theme", "light").unwrap();

    let v_after = db1.data_version().unwrap();
    assert!(
        v_after > v_before,
        "expected PRAGMA data_version to increment ({v_before} -> {v_after})"
    );
    assert_eq!(
        db1.get_setting("active_theme").unwrap().as_deref(),
        Some("light")
    );
}

#[test]
fn concurrent_atomic_invoice_numbering_zero_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("concurrent.db");

    let mut setup_db = Database::open(&db_path).unwrap();
    let (seller_id, _, _, _) = seed_entities(&mut setup_db);
    drop(setup_db);

    let threads = 8usize;
    let per_thread = 15usize;
    let barrier = Arc::new(Barrier::new(threads));

    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let path = db_path.clone();
            let b = Arc::clone(&barrier);
            thread::spawn(move || {
                let mut db = Database::open(&path).unwrap();
                // SQLite's lock queue is unfair: on disks with slow fsync, 8 writers in a tight
                // loop can starve one past the production timeout. Uniqueness is tested here.
                db.connection().busy_timeout(Duration::from_secs(60)).unwrap();
                b.wait();
                let mut allocated = Vec::with_capacity(per_thread);
                for _ in 0..per_thread {
                    let (counter, formatted) = db
                        .allocate_next_invoice_number(seller_id, "RE", 2026)
                        .unwrap();
                    allocated.push((counter, formatted));
                }
                allocated
            })
        })
        .collect();

    let mut all_counters = HashSet::new();
    let mut all_formatted = HashSet::new();
    for h in handles {
        for (c, f) in h.join().unwrap() {
            assert!(all_counters.insert(c), "duplicate counter {c}");
            assert!(all_formatted.insert(f.clone()), "duplicate number {f}");
        }
    }

    let expected_total = (threads * per_thread) as i64;
    assert_eq!(all_counters.len() as i64, expected_total);
    for expected in 1..=expected_total {
        assert!(all_counters.contains(&expected), "missing counter {expected}");
    }
}

#[test]
fn draft_to_finalized_lifecycle_snapshot_immutability_and_no_gap_on_validation_error() {
    let mut db = Database::open_in_memory().unwrap();
    let (seller_id, bank_id, client_id, layout_id) = seed_entities(&mut db);

    // Create an invalid draft (empty line_items) -> finalize must fail and NOT burn sequence #1
    let invalid_draft = Invoice {
        id: 0,
        seller_id,
        bank_account_id: bank_id,
        client_id,
        layout_preset_id: layout_id,
        output_mode: OutputMode::ZugferdEn16931,
        status: InvoiceStatus::Draft,
        prefix: "RE".to_string(),
        invoice_number: None,
        type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
        currency_code: CURRENCY_EUR.to_string(),
        issue_date: date(2026, 12, 29),
        due_date: date(2027, 1, 28),
        service_period_start: Some(date(2026, 12, 1)),
        service_period_end: Some(date(2026, 12, 31)),
        buyer_reference: None,
        buyer_order_reference: None,
        contract_reference: None,
        payment_term_days: 30,
        payment_term_text: Some("Zahlbar innerhalb von 30 Tagen.".to_string()),
        skonto: None,
        prepaid_minor: 0,
        notes: vec![],
        line_items: vec![],
        document_allowances_charges: vec![],
        net_minor: 0,
        vat_minor: 0,
        gross_minor: 0,
        due_payable_minor: 0,
        output_path: None,
        sha256: None,
        template_version: "1.0.0".to_string(),
        created_at: String::new(),
        finalized_at: None,
    };
    let bad_id = db.create_draft_invoice(&invalid_draft).unwrap();
    let err = db.finalize_invoice(bad_id, None, None).unwrap_err();
    assert!(matches!(err, CoreError::ValidationFailed(_)));
    assert!(
        db.get_invoice_sequence(seller_id, "RE", 2026)
            .unwrap()
            .is_none()
    );

    // Valid draft -> finalize allocates RE-2026-001 and freezes snapshot
    let mut valid_draft = invalid_draft;
    valid_draft.line_items = vec![LineItem {
        id: 0,
        sort_order: 0,
        line_id: "1".to_string(),
        name: "Dienstleistungen Dezember 2026".to_string(),
        description: None,
        quantity: dec("142.5"),
        unit_code: "HUR".to_string(),
        net_unit_price: dec("109.00"),
        base_quantity: Decimal::ONE,
        tax_category: TaxCategory::Standard,
        vat_rate: dec("19"),
        allowances_charges: vec![],
        service_period_start: None,
        service_period_end: None,
    }];
    let inv_id = db.create_draft_invoice(&valid_draft).unwrap();
    let (finalized, snapshot) = db
        .finalize_invoice(inv_id, Some("/out/RE-2026-001.pdf"), Some("deadbeef"))
        .unwrap();

    assert_eq!(finalized.status, InvoiceStatus::Finalized);
    assert_eq!(finalized.invoice_number.as_deref(), Some("RE-2026-001"));
    // 142.5 * 109 = 15532.50 net, 2951.175 -> 2951.18 vat, 18483.68 gross
    assert_eq!(finalized.net_minor, 1_553_250);
    assert_eq!(finalized.vat_minor, 295_118);
    assert_eq!(finalized.gross_minor, 1_848_368);
    assert_eq!(snapshot.seller.name, "Max Mustermann");

    // Mutating SellerProfile afterwards must not affect stored InvoiceSnapshot
    let mut updated_seller = db.get_seller_profile(seller_id).unwrap();
    updated_seller.name = "Max Mustermann NEW NAME".to_string();
    db.update_seller_profile(&updated_seller).unwrap();

    let reloaded_snapshot = db.get_invoice_snapshot(inv_id).unwrap();
    assert_eq!(reloaded_snapshot.seller.name, "Max Mustermann");

    // Native SQL SUM() over exact INTEGER minor units
    let sum_gross: i64 = db
        .connection()
        .query_row(
            "SELECT SUM(gross_minor) FROM invoices WHERE status = 'finalized'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sum_gross, 1_848_368);

    // Ledger filter query
    let list = db
        .list_invoices(&InvoiceFilter {
            status: Some(InvoiceStatus::Finalized),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(list.len(), 1);
}

#[test]
fn batch_run_idempotency_and_force_override() {
    let mut db = Database::open_in_memory().unwrap();
    let (seller_id, bank_id, client_id, layout_id) = seed_entities(&mut db);

    let tpl_id = db
        .create_invoice_template(&InvoiceTemplate {
            id: 0,
            name: "Monthly Consulting".to_string(),
            seller_id,
            bank_account_id: bank_id,
            client_id,
            layout_preset_id: layout_id,
            output_mode: OutputMode::ZugferdEn16931,
            prefix: "RE".to_string(),
            payment_term_days: 30,
            payment_term_text: None,
            skonto: None,
            buyer_reference: None,
            lines: vec![TemplateLineItem {
                id: 0,
                sort_order: 0,
                name_template: "Dienstleistungen {Monat} {Jahr}".to_string(),
                description_template: None,
                quantity: Decimal::ONE,
                unit_code: "HUR".to_string(),
                net_unit_price: dec("109"),
                base_quantity: Decimal::ONE,
                tax_category: TaxCategory::Standard,
                vat_rate: dec("19"),
            }],
        })
        .unwrap();

    let job_id = db
        .create_batch_job(&BatchJob {
            id: 0,
            name: "Acme Monthly".to_string(),
            template_id: tpl_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Monthly,
            schedule_expr: None,
            default_quantity: Some(dec("160")),
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();

    let run1 = db.start_batch_run(job_id, "2026-12", false).unwrap();
    db.complete_batch_run(run1, None, BatchRunStatus::Succeeded, None)
        .unwrap();

    // Second non-forced run for same period is rejected
    let dup = db.start_batch_run(job_id, "2026-12", false).unwrap_err();
    assert!(matches!(dup, CoreError::BatchPeriodAlreadyRun { .. }));

    // Forced run succeeds
    let run2 = db.start_batch_run(job_id, "2026-12", true).unwrap();
    assert_eq!(run1, run2);
    db.complete_batch_run(run2, None, BatchRunStatus::Succeeded, None)
        .unwrap();
}

#[test]
fn vacuum_into_and_online_backup() {
    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("src.db");
    let vac_path = dir.path().join("backups/vacuum.db");
    let bkp_path = dir.path().join("backups/online.db");

    let mut db = Database::open(&src_path).unwrap();
    db.set_setting("k", "v123").unwrap();

    db.vacuum_into(&vac_path).unwrap();
    db.backup_to(&bkp_path).unwrap();

    let vac_db = Database::open(&vac_path).unwrap();
    assert_eq!(vac_db.get_setting("k").unwrap().as_deref(), Some("v123"));

    let bkp_db = Database::open(&bkp_path).unwrap();
    assert_eq!(bkp_db.get_setting("k").unwrap().as_deref(), Some("v123"));
}

#[test]
fn paths_precedence_and_unc_rejection() {
    assert!(is_unc_path(&PathBuf::from(r"\\fileserver\share\erechnung.db")));
    assert!(is_unc_path(&PathBuf::from("//fileserver/share/erechnung.db")));
    assert!(is_unc_path(&PathBuf::from(
        r"\\?\UNC\fileserver\share\erechnung.db"
    )));
    assert!(!is_unc_path(&PathBuf::from("/home/ubuntu/erechnung.db")));

    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("config.toml");
    let toml_db = dir.path().join("from_toml.db");
    let env_db = dir.path().join("from_env.db");
    let cli_db = dir.path().join("from_cli.db");

    std::fs::write(
        &cfg_path,
        format!(
            "database_path = {:?}\nlog_level = \"debug\"\n",
            toml_db.to_string_lossy()
        ),
    )
    .unwrap();

    // 1. config.toml overrides defaults
    let paths1 = resolve_paths(
        &BootstrapOverrides {
            config_path: Some(cfg_path.clone()),
            ..Default::default()
        },
        &EnvOverrides::default(),
    )
    .unwrap();
    assert_eq!(paths1.database_path, toml_db);
    assert_eq!(paths1.log_level, "debug");

    // 2. env overrides config.toml
    let paths2 = resolve_paths(
        &BootstrapOverrides {
            config_path: Some(cfg_path.clone()),
            ..Default::default()
        },
        &EnvOverrides {
            database_path: Some(env_db.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(paths2.database_path, env_db);

    // 3. CLI overrides env and config.toml
    let paths3 = resolve_paths(
        &BootstrapOverrides {
            config_path: Some(cfg_path),
            database_path: Some(cli_db.clone()),
            ..Default::default()
        },
        &EnvOverrides {
            database_path: Some(env_db),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(paths3.database_path, cli_db);

    // 4. UNC path rejected
    let unc_err = resolve_paths(
        &BootstrapOverrides {
            database_path: Some(PathBuf::from(r"\\nas\accounting\erechnung.db")),
            ..Default::default()
        },
        &EnvOverrides::default(),
    )
    .unwrap_err();
    assert!(matches!(unc_err, CoreError::UncDatabasePath { .. }));
}

#[test]
fn legacy_config_and_state_json_import() {
    let mut db = Database::open_in_memory().unwrap();

    // Exact format from config.example.json (with leading UTF-8 BOM like Windows PowerShell)
    let config_json = "\u{feff}{
      \"seller\": {
        \"name\": \"Max Mustermann\",
        \"subtitle\": \"Softwareentwicklung & Beratung\",
        \"street\": \"Musterstraße 1\",
        \"postalCode\": \"10115\",
        \"city\": \"Berlin\",
        \"countryCode\": \"DE\",
        \"vatId\": \"DE123456789\",
        \"email\": \"max@mustermann.de\"
      },
      \"buyer\": {
        \"name\": \"Beispiel Auftraggeber GmbH\",
        \"street\": \"Kundenweg 42\",
        \"postalCode\": \"80331\",
        \"city\": \"München\",
        \"countryCode\": \"DE\"
      },
      \"bank\": {
        \"bankName\": \"Beispielbank AG\",
        \"accountHolder\": \"Max Mustermann\",
        \"iban\": \"DE89370400440532013000\",
        \"bic\": \"COBADEFFXXX\"
      },
      \"invoice\": {
        \"hourlyRate\": 109.00,
        \"vatRate\": 19,
        \"paymentTermDays\": 30,
        \"paymentTermText\": \"Zahlbar innerhalb von 30 Tagen ohne Abzug.\",
        \"lineItemTemplate\": \"Dienstleistungen {Monat} {Jahr}\",
        \"prefix\": \"RE\",
        \"outputDirectory\": \".\\\\out\"
      }
    }";

    let state_json = "{
      \"years\": { \"2026\": 12 },
      \"months\": { \"2026-11\": \"RE-2026-011\", \"2026-12\": \"RE-2026-012\" }
    }";

    let summary = import_legacy_json_str(&mut db, config_json, Some(state_json)).unwrap();
    assert_eq!(summary.sequences_imported, 1);
    assert_eq!(summary.billed_months_imported, 2);

    // Next allocated number for 2026 must be 13 (RE-2026-013)
    let (next_num, formatted) = db
        .allocate_next_invoice_number(summary.seller_id, "RE", 2026)
        .unwrap();
    assert_eq!(next_num, 13);
    assert_eq!(formatted, "RE-2026-013");

    // Already-billed month 2026-12 is protected by BatchRun idempotency
    let err = db
        .start_batch_run(summary.batch_job_id, "2026-12", false)
        .unwrap_err();
    assert!(matches!(err, CoreError::BatchPeriodAlreadyRun { .. }));

    // Template was imported with canonical decimal price
    let tpl = db.get_invoice_template(summary.template_id).unwrap();
    assert_eq!(tpl.lines.len(), 1);
    assert_eq!(tpl.lines[0].net_unit_price, dec("109"));
    assert_eq!(tpl.lines[0].unit_code, "HUR");
}

#[test]
fn layout_preset_din5008_settings_roundtrip() {
    let mut db = Database::open_in_memory().unwrap();
    let preset = LayoutPreset {
        letter_form: LetterForm::A,
        logo_max_height_mm: dec("12.5"),
        payment_note: Some("Bitte Rechnungsnummer angeben.".to_string()),
        show_fold_marks: false,
        font_regular_path: Some("/fonts/Corp-Regular.ttf".to_string()),
        font_bold_path: Some("/fonts/Corp-Bold.ttf".to_string()),
        ..LayoutPreset::default()
    };
    let id = db.create_layout_preset(&preset).unwrap();
    assert_eq!(db.get_layout_preset(id).unwrap(), LayoutPreset { id, ..preset });
}

#[test]
fn layout_preset_json_from_older_snapshot_still_loads() {
    let mut json = serde_json::to_value(LayoutPreset::default()).unwrap();
    let fields = json.as_object_mut().unwrap();
    for added_later in [
        "letter_form",
        "logo_max_height_mm",
        "payment_note",
        "show_fold_marks",
        "font_regular_path",
        "font_bold_path",
    ] {
        fields.remove(added_later).unwrap();
    }
    let preset: LayoutPreset = serde_json::from_value(json).unwrap();
    assert_eq!(preset, LayoutPreset::default());
}
