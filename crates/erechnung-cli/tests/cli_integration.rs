use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::str::FromStr;

use erechnung_core::domain::*;
use erechnung_core::storage::{Database, InvoiceFilter};
use rust_decimal::Decimal;
use tempfile::TempDir;

fn bin() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_erechnung-cli"));
    cmd.env_remove("ERECHNUNG_DB")
        .env_remove("ERECHNUNG_CONFIG")
        .env_remove("ERECHNUNG_OUTPUT_DIR")
        .env_remove("ERECHNUNG_LOG_LEVEL");
    cmd
}

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn seed_db(db_path: &Path) -> (i64, i64, i64, i64, i64) {
    let mut db = Database::open(db_path).unwrap();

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
            vat_id: Some("DE987654321".to_string()),
            leitweg_id: Some("991-1234512345-06".to_string()),
            electronic_address: Some(ElectronicAddress::leitweg_id("991-1234512345-06")),
            default_unit_price: Some(dec("100.00")),
            default_tax_category: TaxCategory::Standard,
            default_vat_rate: dec("19"),
            default_payment_term_days: 30,
            archived_at: None,
        })
        .unwrap();

    let layout_id = db.create_layout_preset(&LayoutPreset::default()).unwrap();

    let template_id = db
        .create_invoice_template(&InvoiceTemplate {
            id: 0,
            name: "Monthly Retainer".to_string(),
            seller_id,
            bank_account_id: bank_id,
            client_id,
            layout_preset_id: layout_id,
            output_mode: OutputMode::ZugferdEn16931,
            prefix: "RE".to_string(),
            payment_term_days: 30,
            payment_term_text: Some("Zahlbar innerhalb von 30 Tagen.".to_string()),
            skonto: None,
            buyer_reference: None,
            lines: vec![TemplateLineItem {
                id: 0,
                sort_order: 0,
                name_template: "Dienstleistungen {Monat} {Jahr}".to_string(),
                description_template: Some("Zeitraum {Periode}".to_string()),
                quantity: dec("10"),
                unit_code: "HUR".to_string(),
                net_unit_price: dec("100.00"),
                base_quantity: Decimal::ONE,
                tax_category: TaxCategory::Standard,
                vat_rate: dec("19"),
            }],
        })
        .unwrap();

    (seller_id, bank_id, client_id, layout_id, template_id)
}

#[test]
fn bootstrap_precedence_cli_over_env_over_config_toml() {
    let dir = TempDir::new().unwrap();
    let cfg_db = dir.path().join("cfg.db");
    let env_db = dir.path().join("env.db");
    let cli_db = dir.path().join("cli.db");
    let out_dir = dir.path().join("out");
    let config_toml = dir.path().join("config.toml");

    seed_db(&cfg_db);
    seed_db(&env_db);
    seed_db(&cli_db);

    // Put a uniquely named job in each DB to prove which DB was opened.
    for (db_path, job_name) in [
        (&cfg_db, "JobFromConfig"),
        (&env_db, "JobFromEnv"),
        (&cli_db, "JobFromCli"),
    ] {
        let mut db = Database::open(db_path).unwrap();
        db.create_batch_job(&BatchJob {
            id: 0,
            name: job_name.to_string(),
            template_id: 1,
            enabled: true,
            schedule_kind: BatchScheduleKind::Monthly,
            schedule_expr: None,
            default_quantity: None,
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();
    }

    std::fs::write(
        &config_toml,
        format!(
            "database_path = {:?}\ndefault_output_dir = {:?}\nlog_level = \"warn\"\n",
            cfg_db.to_string_lossy(),
            out_dir.to_string_lossy()
        ),
    )
    .unwrap();

    // 1. config.toml used when env & CLI omitted
    let out = bin()
        .args(["--config", config_toml.to_str().unwrap(), "batch", "list"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("JobFromConfig"));

    // 2. ERECHNUNG_DB overrides config.toml
    let out = bin()
        .env("ERECHNUNG_DB", &env_db)
        .args(["--config", config_toml.to_str().unwrap(), "batch", "list"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("JobFromEnv"));

    // 3. --db overrides ERECHNUNG_DB and config.toml
    let out = bin()
        .env("ERECHNUNG_DB", &env_db)
        .args([
            "--config",
            config_toml.to_str().unwrap(),
            "--db",
            cli_db.to_str().unwrap(),
            "batch",
            "list",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("JobFromCli"));

    // 4. Invalid --log-level exits with code 2
    let out = bin()
        .args([
            "--db",
            cli_db.to_str().unwrap(),
            "--log-level",
            "loud",
            "batch",
            "list",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));

    // 5. UNC database path exits with code 2
    let out = bin()
        .args(["--db", r"\\fileserver\share\erechnung.db", "batch", "list"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn batch_dry_run_idempotency_force_and_list() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("erechnung.db");
    let out_dir = dir.path().join("out");
    let (seller_id, _, _, _, template_id) = seed_db(&db_path);

    {
        let mut db = Database::open(&db_path).unwrap();
        db.create_batch_job(&BatchJob {
            id: 0,
            name: "Acme Monthly".to_string(),
            template_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Monthly,
            schedule_expr: None,
            default_quantity: Some(dec("12.5")),
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();
    }

    // 1. --dry-run validates and renders without burning sequence numbers or mutating DB/files
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-12",
            "--issue-date",
            "2026-12-31",
            "--dry-run",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let dry_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(dry_json[0]["outcome"], "dry_run_ok");
    assert_eq!(dry_json[0]["invoice_number"], "RE-2026-001");
    assert!(!out_dir.exists(), "dry-run must not create output directory");
    {
        let mut db = Database::open(&db_path).unwrap();
        assert!(
            db.get_invoice_sequence(seller_id, "RE", 2026)
                .unwrap()
                .is_none(),
            "dry-run must not allocate sequence number"
        );
        assert!(db.list_invoices(&InvoiceFilter::default()).unwrap().is_empty());
        assert!(db.list_batch_runs(1).unwrap().is_empty());
    }

    // 2. Live run generates PDF/A-3b and allocates RE-2026-001
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-12",
            "--issue-date",
            "2026-12-31",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let live_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(live_json[0]["outcome"], "succeeded");
    assert_eq!(live_json[0]["invoice_number"], "RE-2026-001");
    let pdf_path = PathBuf::from(live_json[0]["output_path"].as_str().unwrap());
    assert!(pdf_path.exists());
    let pdf_bytes = std::fs::read(&pdf_path).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));

    // 3. Re-running same period without --force is idempotent (skipped, exit 0, no sequence burned)
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-12",
            "--issue-date",
            "2026-12-31",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let skip_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(skip_json[0]["outcome"], "skipped");
    {
        let db = Database::open(&db_path).unwrap();
        assert_eq!(
            db.get_invoice_sequence(seller_id, "RE", 2026)
                .unwrap()
                .unwrap()
                .last_number,
            1
        );
    }

    // 4. --force overrides idempotency and allocates RE-2026-002
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-12",
            "--issue-date",
            "2026-12-31",
            "--force",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let force_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(force_json[0]["outcome"], "succeeded");
    assert_eq!(force_json[0]["invoice_number"], "RE-2026-002");

    // 5. batch list shows last run status
    let out = bin()
        .args(["--db", db_path.to_str().unwrap(), "batch", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let list_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(list_json[0]["name"], "Acme Monthly");
    assert_eq!(list_json[0]["last_period"], "2026-12");
    assert_eq!(list_json[0]["last_status"], "succeeded");
}

#[test]
fn batch_partial_failure_returns_exit_code_3_and_due_only_filters_manual() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("erechnung.db");
    let out_dir = dir.path().join("out");
    let (seller_id, bank_id, _, layout_id, good_template_id) = seed_db(&db_path);

    {
        let mut db = Database::open(&db_path).unwrap();
        // Client missing Leitweg-ID + electronic address, paired with XRechnungXml => validation error
        let bad_client_id = db
            .create_client(&Client {
                id: 0,
                name: "Incomplete Public Sector".to_string(),
                address: PostalAddress {
                    street: "Amtsweg 1".to_string(),
                    additional_line: None,
                    postal_code: "10117".to_string(),
                    city: "Berlin".to_string(),
                    country_code: "DE".to_string(),
                },
                vat_id: None,
                leitweg_id: None,
                electronic_address: None,
                default_unit_price: Some(dec("100.00")),
                default_tax_category: TaxCategory::Standard,
                default_vat_rate: dec("19"),
                default_payment_term_days: 30,
                archived_at: None,
            })
            .unwrap();

        let bad_template_id = db
            .create_invoice_template(&InvoiceTemplate {
                id: 0,
                name: "Broken XRechnung".to_string(),
                seller_id,
                bank_account_id: bank_id,
                client_id: bad_client_id,
                layout_preset_id: layout_id,
                output_mode: OutputMode::XRechnungXml,
                prefix: "XR".to_string(),
                payment_term_days: 30,
                payment_term_text: None,
                skonto: None,
                buyer_reference: None,
                lines: vec![TemplateLineItem {
                    id: 0,
                    sort_order: 0,
                    name_template: "Leistung {Quartal} {Jahr}".to_string(),
                    description_template: None,
                    quantity: Decimal::ONE,
                    unit_code: "C62".to_string(),
                    net_unit_price: dec("500.00"),
                    base_quantity: Decimal::ONE,
                    tax_category: TaxCategory::Standard,
                    vat_rate: dec("19"),
                }],
            })
            .unwrap();

        db.create_batch_job(&BatchJob {
            id: 0,
            name: "01-Good-Quarterly".to_string(),
            template_id: good_template_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Quarterly,
            schedule_expr: None,
            default_quantity: None,
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();

        db.create_batch_job(&BatchJob {
            id: 0,
            name: "02-Bad-Quarterly".to_string(),
            template_id: bad_template_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Quarterly,
            schedule_expr: None,
            default_quantity: None,
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();

        db.create_batch_job(&BatchJob {
            id: 0,
            name: "03-Manual-Only".to_string(),
            template_id: good_template_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Manual,
            schedule_expr: None,
            default_quantity: None,
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();
    }

    // Running with --due-only and --period 2026-Q4:
    // 01-Good-Quarterly succeeds, 02-Bad-Quarterly fails, 03-Manual-Only is ignored => exit code 3
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-Q4",
            "--issue-date",
            "2026-12-31",
            "--due-only",
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "stderr: {}", stderr_str(&out));
    let json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    let arr = json.as_array().unwrap();
    assert_eq!(arr.len(), 2, "manual job should be excluded under --due-only");
    assert_eq!(arr[0]["outcome"], "succeeded");
    assert_eq!(arr[1]["outcome"], "failed");

    // Verify failed job did not burn a sequence number
    let db = Database::open(&db_path).unwrap();
    assert!(db.get_invoice_sequence(seller_id, "XR", 2026).unwrap().is_none());
}

#[test]
fn exit_codes_validation_2_and_runtime_1() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("erechnung.db");
    let (_, _, _, _, template_id) = seed_db(&db_path);
    {
        let mut db = Database::open(&db_path).unwrap();
        db.create_batch_job(&BatchJob {
            id: 0,
            name: "ValidJob".to_string(),
            template_id,
            enabled: true,
            schedule_kind: BatchScheduleKind::Monthly,
            schedule_expr: None,
            default_quantity: None,
            output_dir_override: None,
            updated_at: String::new(),
        })
        .unwrap();
    }

    // Invalid clap usage -> exit code 2
    let out = bin().args(["--definitely-unknown-flag"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));

    // Invalid --period -> exit code 2
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--period",
            "2026-13",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));

    // Unknown --job -> exit code 2
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--job",
            "DoesNotExist",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));

    // Runtime I/O error: output-dir is an existing regular file -> exit code 1
    let blocking_file = dir.path().join("not-a-directory");
    std::fs::write(&blocking_file, b"file").unwrap();
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "batch",
            "run",
            "--job",
            "ValidJob",
            "--period",
            "2026-11",
            "--output-dir",
            blocking_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr_str(&out));
}

#[test]
fn invoice_create_and_export_pdf_and_xml() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("erechnung.db");
    let out_dir = dir.path().join("out");
    let (_, _, client_id, _, _) = seed_db(&db_path);

    // 1. Create a Draft only
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "invoice",
            "create",
            "--client",
            &client_id.to_string(),
            "--issue-date",
            "2026-12-15",
            "--line",
            "Beratung:4:HUR:120.00",
            "--draft",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let draft_json: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(draft_json["status"], "draft");
    assert!(draft_json["invoice_number"].is_null());

    // 2. Create & finalize a ZUGFeRD PDF/A-3b invoice
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "--output-dir",
            out_dir.to_str().unwrap(),
            "invoice",
            "create",
            "--client",
            &client_id.to_string(),
            "--issue-date",
            "2026-12-20",
            "--service-period-start",
            "2026-12-01",
            "--service-period-end",
            "2026-12-20",
            "--line",
            "Entwicklung:8:HUR:100.00:S:19",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let created: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(created["status"], "finalized");
    let inv_num = created["invoice_number"].as_str().unwrap().to_string();
    let pdf_path = PathBuf::from(created["output_path"].as_str().unwrap());
    assert!(std::fs::read(&pdf_path).unwrap().starts_with(b"%PDF-"));

    // 3. Export standalone XML from the finalized invoice by --number
    let xml_export_path = dir.path().join("exported.xml");
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "invoice",
            "export",
            "--number",
            &inv_num,
            "--format",
            "xml",
            "--output",
            xml_export_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let xml_text = std::fs::read_to_string(&xml_export_path).unwrap();
    assert!(xml_text.contains("CrossIndustryInvoice"));
    assert!(xml_text.contains(&inv_num));

    // 4. Create an XRechnung XML invoice from JSON --input file
    let spec_path = dir.path().join("xrechnung_spec.json");
    std::fs::write(
        &spec_path,
        format!(
            r#"{{
                "client_id": {client_id},
                "output_mode": "xrechnung_xml",
                "prefix": "XR",
                "issue_date": "2026-12-21",
                "line_items": [
                    {{
                        "name": "Systemintegration",
                        "quantity": "2",
                        "unit_code": "DAY",
                        "net_unit_price": "900.00",
                        "tax_category": "S",
                        "vat_rate": "19"
                    }}
                ]
            }}"#
        ),
    )
    .unwrap();
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "--output-dir",
            out_dir.to_str().unwrap(),
            "invoice",
            "create",
            "--input",
            spec_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let xr_created: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    let xr_id = xr_created["invoice_id"].as_i64().unwrap();
    let xr_path = PathBuf::from(xr_created["output_path"].as_str().unwrap());
    assert!(xr_path.extension().unwrap() == "xml");
    assert!(std::fs::read_to_string(&xr_path).unwrap().contains("xrechnung_3.0"));

    // 5. Exporting --format pdf for an xrechnung_xml invoice -> exit code 2
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "invoice",
            "export",
            "--id",
            &xr_id.to_string(),
            "--format",
            "pdf",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn backup_and_import_legacy() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("erechnung.db");
    let backup_path = dir.path().join("backups").join("erechnung-backup.db");
    let legacy_cfg = dir.path().join("config.json");
    let legacy_state = dir.path().join("state.json");

    std::fs::write(
        &legacy_cfg,
        r#"{
            "seller": {
                "name": "Max Mustermann",
                "subtitle": "Beratung",
                "street": "Musterstraße 1",
                "postalCode": "10115",
                "city": "Berlin",
                "countryCode": "DE",
                "vatId": "DE123456789",
                "email": "max@mustermann.de"
            },
            "buyer": {
                "name": "Legacy Kunde GmbH",
                "street": "Hauptstraße 5",
                "postalCode": "20095",
                "city": "Hamburg",
                "countryCode": "DE"
            },
            "bank": {
                "bankName": "Beispielbank AG",
                "accountHolder": "Max Mustermann",
                "iban": "DE89370400440532013000",
                "bic": "COBADEFFXXX"
            },
            "invoice": {
                "hourlyRate": 110.00,
                "vatRate": 19,
                "paymentTermDays": 14,
                "paymentTermText": "Zahlbar innerhalb von 14 Tagen.",
                "lineItemTemplate": "Dienstleistungen {Monat} {Jahr}",
                "prefix": "RE",
                "outputDirectory": "./out"
            }
        }"#,
    )
    .unwrap();

    std::fs::write(
        &legacy_state,
        r#"{
            "years": { "2026": 5 },
            "months": { "2026-11": "RE-2026-005" }
        }"#,
    )
    .unwrap();

    // 1. import-legacy succeeds
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "import-legacy",
            "--config",
            legacy_cfg.to_str().unwrap(),
            "--state",
            legacy_state.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let imported: serde_json::Value = serde_json::from_str(&stdout_str(&out)).unwrap();
    assert_eq!(imported["sequences_imported"], 1);
    assert_eq!(imported["billed_months_imported"], 1);

    // 2. Missing legacy config returns exit code 1
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "import-legacy",
            "--config",
            dir.path().join("missing.json").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));

    // 3. backup creates a live consistent SQLite database via VACUUM INTO
    let out = bin()
        .args([
            "--db",
            db_path.to_str().unwrap(),
            "backup",
            backup_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    assert!(backup_path.exists());

    // Verify backup contains all imported data
    let backup_db = Database::open(&backup_path).unwrap();
    let jobs = backup_db.list_batch_jobs().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].name, "Legacy Monthly: Legacy Kunde GmbH");
    let seq = backup_db.get_invoice_sequence(1, "RE", 2026).unwrap().unwrap();
    assert_eq!(seq.last_number, 5);
}
