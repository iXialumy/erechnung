use rusqlite_migration::{M, Migrations};

const MIGRATION_0001_INITIAL: &str = r#"
CREATE TABLE app_settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE layout_presets (
    id                  INTEGER PRIMARY KEY,
    name                TEXT NOT NULL UNIQUE,
    is_default          INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    template_version    TEXT NOT NULL DEFAULT '1.0.0',
    margin_top_mm       TEXT NOT NULL,
    margin_bottom_mm    TEXT NOT NULL,
    margin_left_mm      TEXT NOT NULL,
    margin_right_mm     TEXT NOT NULL,
    font_family         TEXT NOT NULL,
    font_size_pt        TEXT NOT NULL,
    accent_color_hex    TEXT NOT NULL,
    logo_path           TEXT,
    header_text         TEXT,
    footer_text         TEXT,
    col_description_pct INTEGER NOT NULL CHECK (col_description_pct > 0),
    col_quantity_pct    INTEGER NOT NULL CHECK (col_quantity_pct > 0),
    col_unit_price_pct  INTEGER NOT NULL CHECK (col_unit_price_pct > 0),
    col_total_pct       INTEGER NOT NULL CHECK (col_total_pct > 0),
    CHECK (col_description_pct + col_quantity_pct + col_unit_price_pct + col_total_pct = 100)
) STRICT;

CREATE TABLE seller_profiles (
    id                   INTEGER PRIMARY KEY,
    name                 TEXT NOT NULL,
    subtitle             TEXT,
    street               TEXT NOT NULL,
    additional_line      TEXT,
    postal_code          TEXT NOT NULL,
    city                 TEXT NOT NULL,
    country_code         TEXT NOT NULL CHECK (length(country_code) = 2),
    vat_id               TEXT,
    tax_number           TEXT,
    contact_name         TEXT,
    contact_phone        TEXT,
    contact_email        TEXT,
    electronic_scheme_id TEXT,
    electronic_value     TEXT,
    is_default           INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1))
) STRICT;

CREATE TABLE bank_accounts (
    id             INTEGER PRIMARY KEY,
    seller_id      INTEGER NOT NULL REFERENCES seller_profiles(id) ON DELETE CASCADE,
    bank_name      TEXT NOT NULL,
    account_holder TEXT NOT NULL,
    iban           TEXT NOT NULL,
    bic            TEXT,
    is_default     INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1))
) STRICT;

CREATE INDEX idx_bank_accounts_seller_id ON bank_accounts(seller_id);

CREATE TABLE clients (
    id                        INTEGER PRIMARY KEY,
    name                      TEXT NOT NULL,
    street                    TEXT NOT NULL,
    additional_line           TEXT,
    postal_code               TEXT NOT NULL,
    city                      TEXT NOT NULL,
    country_code              TEXT NOT NULL CHECK (length(country_code) = 2),
    vat_id                    TEXT,
    leitweg_id                TEXT,
    electronic_scheme_id      TEXT,
    electronic_value          TEXT,
    default_unit_price        TEXT,
    default_tax_category      TEXT NOT NULL DEFAULT 'S' CHECK (default_tax_category IN ('S', 'E', 'AE', 'K', 'G', 'Z')),
    default_vat_rate          TEXT NOT NULL DEFAULT '19',
    default_payment_term_days INTEGER NOT NULL DEFAULT 30 CHECK (default_payment_term_days >= 0),
    archived_at               TEXT
) STRICT;

CREATE INDEX idx_clients_name ON clients(name);

CREATE TABLE invoice_templates (
    id                  INTEGER PRIMARY KEY,
    name                TEXT NOT NULL UNIQUE,
    seller_id           INTEGER NOT NULL REFERENCES seller_profiles(id) ON DELETE RESTRICT,
    bank_account_id     INTEGER NOT NULL REFERENCES bank_accounts(id) ON DELETE RESTRICT,
    client_id           INTEGER NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
    layout_preset_id    INTEGER NOT NULL REFERENCES layout_presets(id) ON DELETE RESTRICT,
    output_mode         TEXT NOT NULL CHECK (output_mode IN ('zugferd_en16931', 'xrechnung_xml', 'zugferd_xrechnung')),
    prefix              TEXT NOT NULL,
    payment_term_days   INTEGER NOT NULL CHECK (payment_term_days >= 0),
    payment_term_text   TEXT,
    skonto_days         INTEGER,
    skonto_percent      TEXT,
    skonto_basis_amount TEXT,
    buyer_reference     TEXT
) STRICT;

CREATE TABLE invoice_template_lines (
    id                   INTEGER PRIMARY KEY,
    template_id          INTEGER NOT NULL REFERENCES invoice_templates(id) ON DELETE CASCADE,
    sort_order           INTEGER NOT NULL,
    name_template        TEXT NOT NULL,
    description_template TEXT,
    quantity             TEXT NOT NULL,
    unit_code            TEXT NOT NULL,
    net_unit_price       TEXT NOT NULL,
    base_quantity        TEXT NOT NULL DEFAULT '1',
    tax_category         TEXT NOT NULL CHECK (tax_category IN ('S', 'E', 'AE', 'K', 'G', 'Z')),
    vat_rate             TEXT NOT NULL
) STRICT;

CREATE INDEX idx_invoice_template_lines_template_id ON invoice_template_lines(template_id, sort_order);

CREATE TABLE invoice_sequences (
    seller_id   INTEGER NOT NULL REFERENCES seller_profiles(id) ON DELETE RESTRICT,
    prefix      TEXT NOT NULL,
    year        INTEGER NOT NULL,
    last_number INTEGER NOT NULL CHECK (last_number >= 0),
    PRIMARY KEY (seller_id, prefix, year)
) STRICT;

CREATE TABLE invoices (
    id                          INTEGER PRIMARY KEY,
    seller_id                   INTEGER NOT NULL REFERENCES seller_profiles(id) ON DELETE RESTRICT,
    bank_account_id             INTEGER NOT NULL REFERENCES bank_accounts(id) ON DELETE RESTRICT,
    client_id                   INTEGER NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
    layout_preset_id            INTEGER NOT NULL REFERENCES layout_presets(id) ON DELETE RESTRICT,
    output_mode                 TEXT NOT NULL CHECK (output_mode IN ('zugferd_en16931', 'xrechnung_xml', 'zugferd_xrechnung')),
    status                      TEXT NOT NULL CHECK (status IN ('draft', 'finalized')),
    prefix                      TEXT NOT NULL,
    invoice_number              TEXT,
    type_code                   TEXT NOT NULL DEFAULT '380' CHECK (type_code = '380'),
    currency_code               TEXT NOT NULL DEFAULT 'EUR' CHECK (currency_code = 'EUR'),
    issue_date                  TEXT NOT NULL,
    due_date                    TEXT NOT NULL,
    service_period_start        TEXT,
    service_period_end          TEXT,
    buyer_reference             TEXT,
    buyer_order_reference       TEXT,
    contract_reference          TEXT,
    payment_term_days           INTEGER NOT NULL CHECK (payment_term_days >= 0),
    payment_term_text           TEXT,
    skonto_days                 INTEGER,
    skonto_percent              TEXT,
    skonto_basis_amount         TEXT,
    prepaid_minor               INTEGER NOT NULL DEFAULT 0,
    notes_json                  TEXT NOT NULL DEFAULT '[]',
    doc_allowances_charges_json TEXT NOT NULL DEFAULT '[]',
    net_minor                   INTEGER NOT NULL DEFAULT 0,
    vat_minor                   INTEGER NOT NULL DEFAULT 0,
    gross_minor                 INTEGER NOT NULL DEFAULT 0,
    due_payable_minor           INTEGER NOT NULL DEFAULT 0,
    output_path                 TEXT,
    sha256                      TEXT,
    template_version            TEXT NOT NULL DEFAULT '1.0.0',
    created_at                  TEXT NOT NULL,
    finalized_at                TEXT,
    UNIQUE (seller_id, invoice_number)
) STRICT;

CREATE INDEX idx_invoices_client_id ON invoices(client_id);
CREATE INDEX idx_invoices_issue_date ON invoices(issue_date);
CREATE INDEX idx_invoices_status ON invoices(status);

CREATE TABLE invoice_line_items (
    id                      INTEGER PRIMARY KEY,
    invoice_id              INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
    sort_order              INTEGER NOT NULL,
    line_id                 TEXT NOT NULL,
    name                    TEXT NOT NULL,
    description             TEXT,
    quantity                TEXT NOT NULL,
    unit_code               TEXT NOT NULL,
    net_unit_price          TEXT NOT NULL,
    base_quantity           TEXT NOT NULL DEFAULT '1',
    tax_category            TEXT NOT NULL CHECK (tax_category IN ('S', 'E', 'AE', 'K', 'G', 'Z')),
    vat_rate                TEXT NOT NULL,
    allowances_charges_json TEXT NOT NULL DEFAULT '[]',
    service_period_start    TEXT,
    service_period_end      TEXT,
    line_net_minor          INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX idx_invoice_line_items_invoice_id ON invoice_line_items(invoice_id, sort_order);

CREATE TABLE invoice_snapshots (
    invoice_id       INTEGER PRIMARY KEY REFERENCES invoices(id) ON DELETE CASCADE,
    snapshot_json    TEXT NOT NULL,
    template_version TEXT NOT NULL,
    captured_at      TEXT NOT NULL
) STRICT;

CREATE TABLE batch_jobs (
    id                  INTEGER PRIMARY KEY,
    name                TEXT NOT NULL UNIQUE,
    template_id         INTEGER NOT NULL REFERENCES invoice_templates(id) ON DELETE RESTRICT,
    enabled             INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    schedule_kind       TEXT NOT NULL CHECK (schedule_kind IN ('monthly', 'quarterly', 'manual')),
    schedule_expr       TEXT,
    default_quantity    TEXT,
    output_dir_override TEXT,
    updated_at          TEXT NOT NULL
) STRICT;

CREATE TABLE batch_runs (
    id            INTEGER PRIMARY KEY,
    batch_job_id  INTEGER NOT NULL REFERENCES batch_jobs(id) ON DELETE CASCADE,
    period_key    TEXT NOT NULL,
    invoice_id    INTEGER REFERENCES invoices(id) ON DELETE SET NULL,
    status        TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'skipped')),
    error_message TEXT,
    started_at    TEXT NOT NULL,
    finished_at   TEXT,
    UNIQUE (batch_job_id, period_key)
) STRICT;

CREATE INDEX idx_batch_runs_job_period ON batch_runs(batch_job_id, period_key);
"#;

const MIGRATION_0002_LAYOUT_DIN5008: &str = r#"
ALTER TABLE layout_presets ADD COLUMN letter_form TEXT NOT NULL DEFAULT 'B' CHECK (letter_form IN ('A', 'B'));
ALTER TABLE layout_presets ADD COLUMN logo_max_height_mm TEXT NOT NULL DEFAULT '20';
ALTER TABLE layout_presets ADD COLUMN payment_note TEXT;
ALTER TABLE layout_presets ADD COLUMN show_fold_marks INTEGER NOT NULL DEFAULT 1 CHECK (show_fold_marks IN (0, 1));
ALTER TABLE layout_presets ADD COLUMN font_regular_path TEXT;
ALTER TABLE layout_presets ADD COLUMN font_bold_path TEXT;
"#;

/// Declarative `PRAGMA user_version` migrations for `erechnung.db`.
pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(MIGRATION_0001_INITIAL),
        M::up(MIGRATION_0002_LAYOUT_DIN5008),
    ])
}
