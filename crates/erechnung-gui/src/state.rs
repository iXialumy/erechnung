//! Elm-architecture application state, `Message` enum, `update`, and `PRAGMA data_version` polling.

use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use erechnung_core::domain::calculation::calculate_invoice_totals;
use erechnung_core::domain::money::{canonical_decimal_str, decimal_to_minor, minor_to_decimal};
use erechnung_core::domain::validation::{ValidationReport, validate_invoice};
use erechnung_core::domain::{
    AllowanceCharge, AllowanceChargeKind, BankAccount, BatchJob, BatchRun, BatchScheduleKind,
    CURRENCY_EUR, Client, ElectronicAddress, INVOICE_TYPE_CODE_STANDARD, Invoice, InvoiceStatus,
    InvoiceTemplate, LayoutPreset, LetterForm, LineItem, OutputMode, PostalAddress, SellerContact,
    SellerProfile, SkontoTerm, TaxCategory, TemplateLineItem,
};
use erechnung_core::storage::{
    AppPaths, BootstrapOverrides, Database, EnvOverrides, InvoiceFilter, import_legacy_json_files,
    resolve_paths,
};
use erechnung_render::{InvoiceDocument, PreviewOptions, render_preview, validate_layout};
use iced::{Color, Subscription, Task, Vector};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, Zoned};
use rust_decimal::Decimal;

use crate::batch::{BatchActionReport, default_period_key, dry_run_batch_job, run_batch_job_now};
use crate::db_ops;
use crate::export::{finalize_and_export_draft, reexport_finalized_invoice};
use crate::layout_bounds::{
    FONT_SIZE_MAX_PT, FONT_SIZE_MIN_PT, LOGO_HEIGHT_MIN_MM, MARGIN_BOTTOM_MAX_MM,
    MARGIN_BOTTOM_MIN_MM, MARGIN_LEFT_MAX_MM, MARGIN_LEFT_MIN_MM, MARGIN_RIGHT_MAX_MM,
    MARGIN_RIGHT_MIN_MM, MARGIN_TOP_MAX_MM, MARGIN_TOP_MIN_MM, clamp_layout_preset,
    format_hex_color, half_step_decimal, integer_decimal, max_logo_height_mm, parse_hex_color,
    set_column_pct,
};
use crate::ledger_preview::{LedgerPreview, load_ledger_preview};
use crate::preview::{CachedPage, PREVIEW_PIXEL_PER_PT, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP};
use crate::style::PillTone;

pub const ALL_OUTPUT_MODES: [OutputMode; 3] = [
    OutputMode::ZugferdEn16931,
    OutputMode::XRechnungXml,
    OutputMode::ZugferdXRechnung,
];

pub const ALL_TAX_CATEGORIES: [TaxCategory; 6] = [
    TaxCategory::Standard,
    TaxCategory::ExemptKleinunternehmer,
    TaxCategory::ReverseCharge,
    TaxCategory::IntraCommunity,
    TaxCategory::ExportNonEu,
    TaxCategory::ZeroRated,
];

pub const ALL_SCHEDULE_KINDS: [BatchScheduleKind; 3] = [
    BatchScheduleKind::Monthly,
    BatchScheduleKind::Quarterly,
    BatchScheduleKind::Manual,
];

pub const ALL_LETTER_FORMS: [LetterForm; 2] = [LetterForm::A, LetterForm::B];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Compose,
    Parties,
    Ledger,
    BatchJobs,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    InvoiceData,
    Din5008Layout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartiesSubTab {
    Sellers,
    BankAccounts,
    Clients,
    Templates,
}

/// Editable line-item text buffer for smooth typing before decimal parsing.
#[derive(Debug, Clone)]
pub struct LineItemInput {
    pub name: String,
    pub description: String,
    pub quantity: String,
    pub unit_code: String,
    pub net_unit_price: String,
    pub tax_category: TaxCategory,
    pub vat_rate: String,
    pub discount_amount: String,
    pub discount_reason: String,
    pub charge_amount: String,
    pub charge_reason: String,
}

impl LineItemInput {
    pub fn default_new() -> Self {
        Self {
            name: "Consulting Services".to_string(),
            description: String::new(),
            quantity: "1".to_string(),
            unit_code: "HUR".to_string(),
            net_unit_price: "100.00".to_string(),
            tax_category: TaxCategory::Standard,
            vat_rate: "19".to_string(),
            discount_amount: String::new(),
            discount_reason: String::new(),
            charge_amount: String::new(),
            charge_reason: String::new(),
        }
    }

    pub fn from_line_item(item: &LineItem) -> Self {
        let mut discount_amount = String::new();
        let mut discount_reason = String::new();
        let mut charge_amount = String::new();
        let mut charge_reason = String::new();
        for ac in &item.allowances_charges {
            match ac.kind {
                AllowanceChargeKind::Allowance if discount_amount.is_empty() => {
                    discount_amount = canonical_decimal_str(ac.actual_amount);
                    discount_reason = ac.reason.clone().unwrap_or_default();
                }
                AllowanceChargeKind::Charge if charge_amount.is_empty() => {
                    charge_amount = canonical_decimal_str(ac.actual_amount);
                    charge_reason = ac.reason.clone().unwrap_or_default();
                }
                _ => {}
            }
        }
        Self {
            name: item.name.clone(),
            description: item.description.clone().unwrap_or_default(),
            quantity: canonical_decimal_str(item.quantity),
            unit_code: item.unit_code.clone(),
            net_unit_price: canonical_decimal_str(item.net_unit_price),
            tax_category: item.tax_category,
            vat_rate: canonical_decimal_str(item.vat_rate),
            discount_amount,
            discount_reason,
            charge_amount,
            charge_reason,
        }
    }

    pub fn to_line_item(&self, idx: usize) -> LineItem {
        let qty = Decimal::from_str(self.quantity.trim()).unwrap_or(Decimal::ZERO);
        let price = Decimal::from_str(self.net_unit_price.trim()).unwrap_or(Decimal::ZERO);
        let vat_rate = Decimal::from_str(self.vat_rate.trim()).unwrap_or(Decimal::ZERO);
        let mut allowances_charges = Vec::new();
        if let Ok(disc) = Decimal::from_str(self.discount_amount.trim())
            && disc > Decimal::ZERO
        {
            allowances_charges.push(AllowanceCharge {
                kind: AllowanceChargeKind::Allowance,
                calculation_percent: None,
                basis_amount: None,
                actual_amount: disc,
                reason_code: Some("95".to_string()),
                reason: opt_non_empty(&self.discount_reason)
                    .or_else(|| Some("Line discount".to_string())),
                tax_category: None,
                vat_rate: None,
            });
        }
        if let Ok(chg) = Decimal::from_str(self.charge_amount.trim())
            && chg > Decimal::ZERO
        {
            allowances_charges.push(AllowanceCharge {
                kind: AllowanceChargeKind::Charge,
                calculation_percent: None,
                basis_amount: None,
                actual_amount: chg,
                reason_code: Some("FC".to_string()),
                reason: opt_non_empty(&self.charge_reason)
                    .or_else(|| Some("Line surcharge".to_string())),
                tax_category: None,
                vat_rate: None,
            });
        }
        LineItem {
            id: 0,
            sort_order: idx as i32,
            line_id: (idx + 1).to_string(),
            name: self.name.clone(),
            description: opt_non_empty(&self.description),
            quantity: qty,
            unit_code: self.unit_code.clone(),
            net_unit_price: price,
            base_quantity: Decimal::ONE,
            tax_category: self.tax_category,
            vat_rate,
            allowances_charges,
            service_period_start: None,
            service_period_end: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DocAllowanceInput {
    pub kind: AllowanceChargeKind,
    pub amount: String,
    pub reason: String,
    pub tax_category: TaxCategory,
    pub vat_rate: String,
}

impl DocAllowanceInput {
    pub fn default_new(kind: AllowanceChargeKind) -> Self {
        Self {
            kind,
            amount: "10.00".to_string(),
            reason: match kind {
                AllowanceChargeKind::Allowance => "Document discount".to_string(),
                AllowanceChargeKind::Charge => "Shipping / handling".to_string(),
            },
            tax_category: TaxCategory::Standard,
            vat_rate: "19".to_string(),
        }
    }

    pub fn to_allowance_charge(&self) -> AllowanceCharge {
        let amt = Decimal::from_str(self.amount.trim()).unwrap_or(Decimal::ZERO);
        let rate = Decimal::from_str(self.vat_rate.trim()).unwrap_or(Decimal::ZERO);
        AllowanceCharge {
            kind: self.kind,
            calculation_percent: None,
            basis_amount: None,
            actual_amount: amt,
            reason_code: None,
            reason: opt_non_empty(&self.reason),
            tax_category: Some(self.tax_category),
            vat_rate: Some(rate),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SellerForm {
    pub editing_id: Option<i64>,
    pub name: String,
    pub subtitle: String,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub country_code: String,
    pub vat_id: String,
    pub tax_number: String,
    pub contact_name: String,
    pub contact_phone: String,
    pub contact_email: String,
    pub electronic_scheme: String,
    pub electronic_value: String,
    pub is_default: bool,
}

impl SellerForm {
    pub fn new_empty() -> Self {
        Self {
            country_code: "DE".to_string(),
            electronic_scheme: "EM".to_string(),
            is_default: true,
            ..Self::default()
        }
    }

    pub fn from_profile(p: &SellerProfile) -> Self {
        Self {
            editing_id: Some(p.id),
            name: p.name.clone(),
            subtitle: p.subtitle.clone().unwrap_or_default(),
            street: p.address.street.clone(),
            postal_code: p.address.postal_code.clone(),
            city: p.address.city.clone(),
            country_code: p.address.country_code.clone(),
            vat_id: p.vat_id.clone().unwrap_or_default(),
            tax_number: p.tax_number.clone().unwrap_or_default(),
            contact_name: p
                .contact
                .as_ref()
                .map(|c| c.name.clone())
                .unwrap_or_default(),
            contact_phone: p
                .contact
                .as_ref()
                .map(|c| c.phone.clone())
                .unwrap_or_default(),
            contact_email: p
                .contact
                .as_ref()
                .map(|c| c.email.clone())
                .unwrap_or_default(),
            electronic_scheme: p
                .electronic_address
                .as_ref()
                .map(|e| e.scheme_id.clone())
                .unwrap_or_else(|| "EM".to_string()),
            electronic_value: p
                .electronic_address
                .as_ref()
                .map(|e| e.value.clone())
                .unwrap_or_default(),
            is_default: p.is_default,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BankForm {
    pub editing_id: Option<i64>,
    pub seller_id: Option<i64>,
    pub bank_name: String,
    pub account_holder: String,
    pub iban: String,
    pub bic: String,
    pub is_default: bool,
}

impl BankForm {
    pub fn new_empty(seller_id: Option<i64>) -> Self {
        Self {
            seller_id,
            is_default: true,
            ..Self::default()
        }
    }

    pub fn from_account(b: &BankAccount) -> Self {
        Self {
            editing_id: Some(b.id),
            seller_id: Some(b.seller_id),
            bank_name: b.bank_name.clone(),
            account_holder: b.account_holder.clone(),
            iban: b.iban.clone(),
            bic: b.bic.clone().unwrap_or_default(),
            is_default: b.is_default,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClientForm {
    pub editing_id: Option<i64>,
    pub name: String,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub country_code: String,
    pub vat_id: String,
    pub leitweg_id: String,
    pub electronic_scheme: String,
    pub electronic_value: String,
    pub default_unit_price: String,
    pub default_tax_category: TaxCategory,
    pub default_vat_rate: String,
    pub default_payment_term_days: String,
}

impl ClientForm {
    pub fn new_empty() -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            street: String::new(),
            postal_code: String::new(),
            city: String::new(),
            country_code: "DE".to_string(),
            vat_id: String::new(),
            leitweg_id: String::new(),
            electronic_scheme: "EM".to_string(),
            electronic_value: String::new(),
            default_unit_price: "100.00".to_string(),
            default_tax_category: TaxCategory::Standard,
            default_vat_rate: "19".to_string(),
            default_payment_term_days: "14".to_string(),
        }
    }

    pub fn from_client(c: &Client) -> Self {
        Self {
            editing_id: Some(c.id),
            name: c.name.clone(),
            street: c.address.street.clone(),
            postal_code: c.address.postal_code.clone(),
            city: c.address.city.clone(),
            country_code: c.address.country_code.clone(),
            vat_id: c.vat_id.clone().unwrap_or_default(),
            leitweg_id: c.leitweg_id.clone().unwrap_or_default(),
            electronic_scheme: c
                .electronic_address
                .as_ref()
                .map(|e| e.scheme_id.clone())
                .unwrap_or_else(|| "EM".to_string()),
            electronic_value: c
                .electronic_address
                .as_ref()
                .map(|e| e.value.clone())
                .unwrap_or_default(),
            default_unit_price: c
                .default_unit_price
                .map(canonical_decimal_str)
                .unwrap_or_default(),
            default_tax_category: c.default_tax_category,
            default_vat_rate: canonical_decimal_str(c.default_vat_rate),
            default_payment_term_days: c.default_payment_term_days.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TemplateForm {
    pub editing_id: Option<i64>,
    pub name: String,
    pub seller_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub client_id: Option<i64>,
    pub layout_preset_id: Option<i64>,
    pub output_mode: OutputMode,
    pub prefix: String,
    pub payment_term_days: String,
    pub buyer_reference: String,
    pub line_name_template: String,
    pub line_quantity: String,
    pub line_unit_code: String,
    pub line_unit_price: String,
    pub line_tax_category: TaxCategory,
    pub line_vat_rate: String,
}

impl TemplateForm {
    pub fn new_empty(
        seller_id: Option<i64>,
        bank_account_id: Option<i64>,
        client_id: Option<i64>,
        layout_preset_id: Option<i64>,
    ) -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            seller_id,
            bank_account_id,
            client_id,
            layout_preset_id,
            output_mode: OutputMode::ZugferdEn16931,
            prefix: "RE".to_string(),
            payment_term_days: "14".to_string(),
            buyer_reference: String::new(),
            line_name_template: "Monthly Retainer {period}".to_string(),
            line_quantity: "1".to_string(),
            line_unit_code: "MON".to_string(),
            line_unit_price: "1000.00".to_string(),
            line_tax_category: TaxCategory::Standard,
            line_vat_rate: "19".to_string(),
        }
    }

    pub fn from_template(t: &InvoiceTemplate) -> Self {
        let first = t.lines.first();
        Self {
            editing_id: Some(t.id),
            name: t.name.clone(),
            seller_id: Some(t.seller_id),
            bank_account_id: Some(t.bank_account_id),
            client_id: Some(t.client_id),
            layout_preset_id: Some(t.layout_preset_id),
            output_mode: t.output_mode,
            prefix: t.prefix.clone(),
            payment_term_days: t.payment_term_days.to_string(),
            buyer_reference: t.buyer_reference.clone().unwrap_or_default(),
            line_name_template: first
                .map(|l| l.name_template.clone())
                .unwrap_or_else(|| "Services {period}".to_string()),
            line_quantity: first
                .map(|l| canonical_decimal_str(l.quantity))
                .unwrap_or_else(|| "1".to_string()),
            line_unit_code: first
                .map(|l| l.unit_code.clone())
                .unwrap_or_else(|| "HUR".to_string()),
            line_unit_price: first
                .map(|l| canonical_decimal_str(l.net_unit_price))
                .unwrap_or_else(|| "100.00".to_string()),
            line_tax_category: first
                .map(|l| l.tax_category)
                .unwrap_or(TaxCategory::Standard),
            line_vat_rate: first
                .map(|l| canonical_decimal_str(l.vat_rate))
                .unwrap_or_else(|| "19".to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatchJobForm {
    pub editing_id: Option<i64>,
    pub name: String,
    pub template_id: Option<i64>,
    pub schedule_kind: BatchScheduleKind,
    pub default_quantity: String,
    pub output_dir_override: String,
    pub enabled: bool,
}

impl BatchJobForm {
    pub fn new_empty(template_id: Option<i64>) -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            template_id,
            schedule_kind: BatchScheduleKind::Monthly,
            default_quantity: String::new(),
            output_dir_override: String::new(),
            enabled: true,
        }
    }

    pub fn from_job(job: &BatchJob) -> Self {
        Self {
            editing_id: Some(job.id),
            name: job.name.clone(),
            template_id: Some(job.template_id),
            schedule_kind: job.schedule_kind,
            default_quantity: job
                .default_quantity
                .map(canonical_decimal_str)
                .unwrap_or_default(),
            output_dir_override: job.output_dir_override.clone().unwrap_or_default(),
            enabled: job.enabled,
        }
    }
}

#[derive(Debug, Clone)]
pub enum LineField {
    Name(String),
    Description(String),
    Quantity(String),
    UnitCode(String),
    NetUnitPrice(String),
    TaxCategory(TaxCategory),
    VatRate(String),
    DiscountAmount(String),
    DiscountReason(String),
    ChargeAmount(String),
    ChargeReason(String),
}

#[derive(Debug, Clone)]
pub enum DocAllowanceField {
    Kind(AllowanceChargeKind),
    Amount(String),
    Reason(String),
    TaxCategory(TaxCategory),
    VatRate(String),
}

#[derive(Debug, Clone)]
pub enum SellerField {
    Name(String),
    Subtitle(String),
    Street(String),
    PostalCode(String),
    City(String),
    CountryCode(String),
    VatId(String),
    TaxNumber(String),
    ContactName(String),
    ContactPhone(String),
    ContactEmail(String),
    ElectronicScheme(String),
    ElectronicValue(String),
    IsDefault(bool),
}

#[derive(Debug, Clone)]
pub enum BankField {
    SellerId(i64),
    BankName(String),
    AccountHolder(String),
    Iban(String),
    Bic(String),
    IsDefault(bool),
}

#[derive(Debug, Clone)]
pub enum ClientField {
    Name(String),
    Street(String),
    PostalCode(String),
    City(String),
    CountryCode(String),
    VatId(String),
    LeitwegId(String),
    ElectronicScheme(String),
    ElectronicValue(String),
    DefaultUnitPrice(String),
    DefaultTaxCategory(TaxCategory),
    DefaultVatRate(String),
    DefaultPaymentTermDays(String),
}

#[derive(Debug, Clone)]
pub enum TemplateField {
    Name(String),
    SellerId(i64),
    BankAccountId(i64),
    ClientId(i64),
    LayoutPresetId(i64),
    OutputMode(OutputMode),
    Prefix(String),
    PaymentTermDays(String),
    BuyerReference(String),
    LineNameTemplate(String),
    LineQuantity(String),
    LineUnitCode(String),
    LineUnitPrice(String),
    LineTaxCategory(TaxCategory),
    LineVatRate(String),
}

#[derive(Debug, Clone)]
pub enum BatchFormField {
    Name(String),
    TemplateId(i64),
    ScheduleKind(BatchScheduleKind),
    DefaultQuantity(String),
    OutputDirOverride(String),
    Enabled(bool),
}

#[derive(Debug, Clone)]
pub enum Message {
    // Top-level navigation
    SelectTab(ActiveTab),
    SelectInspectorTab(InspectorTab),
    ToggleInspector,
    SelectPartiesSubTab(PartiesSubTab),
    DismissBanner,

    // Preview viewport controls
    PreviewZoomChanged(f32),
    PreviewZoomIn,
    PreviewZoomOut,
    PreviewResetView,
    PreviewPanChanged(Vector),
    PreviewPageSelect(usize),
    ToggleDinOverlay(bool),

    // Compose: Invoice Data
    SelectSeller(i64),
    SelectBankAccount(i64),
    SelectClient(i64),
    SelectLayoutPreset(i64),
    LoadFromTemplate(i64),
    SetOutputMode(OutputMode),
    SetPrefix(String),
    SetIssueDate(String),
    SetDueDate(String),
    SetServiceStart(String),
    SetServiceEnd(String),
    SetBuyerReference(String),
    SetOrderReference(String),
    SetPaymentTermDays(String),
    SetPaymentTermText(String),
    ToggleSkonto(bool),
    SetSkontoDays(String),
    SetSkontoPercent(String),
    SetSkontoBasis(String),
    SetPrepaidAmount(String),
    AddLineItem,
    RemoveLineItem(usize),
    UpdateLineItem(usize, LineField),
    AddDocAllowance(AllowanceChargeKind),
    RemoveDocAllowance(usize),
    UpdateDocAllowance(usize, DocAllowanceField),
    FinalizeAndExport,

    // Compose: DIN 5008 Layout
    SetLetterForm(LetterForm),
    SetMarginTop(f32),
    SetMarginBottom(f32),
    SetMarginLeft(f32),
    SetMarginRight(f32),
    SetFontFamily(String),
    SetFontSize(f32),
    PickFontRegular,
    ClearFontRegular,
    PickFontBold,
    ClearFontBold,
    SetAccentColorHex(String),
    OpenColorPicker,
    CancelColorPicker,
    SubmitColorPicker(Color),
    PickLogo,
    ClearLogo,
    SetLogoMaxHeight(f32),
    SetColumnPct(usize, u8),
    SetHeaderText(String),
    SetFooterText(String),
    SetPaymentNote(String),
    ToggleFoldMarks(bool),
    SaveCurrentLayoutPreset,

    // Clients & Sellers CRUD
    EditSeller(Option<i64>),
    UpdateSellerForm(SellerField),
    SaveSeller,
    EditBank(Option<i64>),
    UpdateBankForm(BankField),
    SaveBank,
    EditClient(Option<i64>),
    UpdateClientForm(ClientField),
    SaveClient,
    ArchiveClient(i64),
    EditTemplate(Option<i64>),
    UpdateTemplateForm(TemplateField),
    SaveTemplate,

    // Ledger
    LedgerSearchChanged(String),
    LedgerStatusFilterChanged(Option<InvoiceStatus>),
    LedgerModeFilterChanged(Option<OutputMode>),
    LedgerSelectInvoice(i64),
    LedgerPreviewZoomChanged(f32),
    LedgerPreviewPanChanged(Vector),
    LedgerPreviewPageSelect(usize),
    LedgerPreviewReset,
    LedgerOpenInOsViewer(i64),
    LedgerReexport(i64),

    // Batch Jobs
    EditBatchJob(Option<i64>),
    UpdateBatchJobForm(BatchFormField),
    SaveBatchJob,
    ToggleBatchJobEnabled(i64, bool),
    SetBatchPeriodKey(String),
    ToggleBatchForce(bool),
    DryRunBatchJob(i64),
    RunBatchJobNow(i64),

    // Settings & Freshness
    BackupDatabase,
    ImportLegacyJson,
    SetNewPresetName(String),
    SaveLayoutPresetAsNew,
    SetDefaultLayoutPreset(i64),
    PollDataVersion,
}

pub struct App {
    pub db: Database,
    pub paths: AppPaths,
    pub config_toml_exists: bool,
    pub config_toml_summary: String,
    pub last_data_version: i64,
    pub external_sync_count: u64,

    // Navigation
    pub active_tab: ActiveTab,
    pub inspector_tab: InspectorTab,
    pub inspector_collapsed: bool,
    pub parties_sub_tab: PartiesSubTab,
    pub status_banner: Option<(PillTone, String)>,

    // Master data loaded from SQLite
    pub sellers: Vec<SellerProfile>,
    pub banks: Vec<BankAccount>,
    pub clients: Vec<Client>,
    pub layout_presets: Vec<LayoutPreset>,
    pub templates: Vec<InvoiceTemplate>,
    pub invoices: Vec<Invoice>,
    pub batch_jobs: Vec<BatchJob>,
    pub latest_batch_runs: HashMap<i64, BatchRun>,

    // Compose & Preview state
    pub draft: Invoice,
    pub issue_date_str: String,
    pub due_date_str: String,
    pub service_start_str: String,
    pub service_end_str: String,
    pub payment_term_days_str: String,
    pub skonto_enabled: bool,
    pub skonto_days_str: String,
    pub skonto_percent_str: String,
    pub skonto_basis_str: String,
    pub prepaid_str: String,
    pub line_inputs: Vec<LineItemInput>,
    pub doc_allowance_inputs: Vec<DocAllowanceInput>,

    pub layout_draft: LayoutPreset,
    pub show_color_picker: bool,
    pub validation: ValidationReport,
    pub layout_error: Option<String>,
    pub preview_pages: Vec<CachedPage>,
    pub preview_page_index: usize,
    pub preview_zoom: f32,
    pub preview_pan: Vector,
    pub din_overlay: bool,
    pub preview_error: Option<String>,

    // Parties forms
    pub seller_form: SellerForm,
    pub bank_form: BankForm,
    pub client_form: ClientForm,
    pub template_form: TemplateForm,

    // Ledger state
    pub ledger_search: String,
    pub ledger_status_filter: Option<InvoiceStatus>,
    pub ledger_mode_filter: Option<OutputMode>,
    pub selected_ledger_invoice_id: Option<i64>,
    pub ledger_preview: Option<LedgerPreview>,
    pub ledger_preview_page: usize,
    pub ledger_zoom: f32,
    pub ledger_pan: Vector,
    pub ledger_preview_error: Option<String>,

    // Batch state
    pub batch_job_form: BatchJobForm,
    pub batch_period_input: String,
    pub batch_force: bool,
    pub last_batch_report: Option<BatchActionReport>,

    // Settings state
    pub new_preset_name: String,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let paths = resolve_paths(
            &BootstrapOverrides::default(),
            &EnvOverrides::from_process_env(),
        )
        .unwrap_or_else(|_| AppPaths {
            database_path: PathBuf::from("erechnung.db"),
            config_path: PathBuf::from("config.toml"),
            default_output_dir: PathBuf::from("invoices"),
            cache_dir: PathBuf::from(".cache"),
            log_level: "info".to_string(),
        });
        let db = Database::open(&paths.database_path).unwrap_or_else(|_| {
            Database::open_in_memory().expect("in-memory SQLite fallback must open")
        });
        (Self::new_with_db(db, paths, true), Task::none())
    }

    /// Construct `App` over any `Database` (including `Database::open_in_memory()` in unit tests).
    /// Set `render_initial_preview = false` in fast state-only tests when Typst rendering isn't needed.
    pub fn new_with_db(mut db: Database, paths: AppPaths, render_initial_preview: bool) -> Self {
        let default_layout = db_ops::ensure_default_layout_preset(&mut db)
            .unwrap_or_else(|_| LayoutPreset::default());
        let last_data_version = db.data_version().unwrap_or(0);

        let config_toml_exists = paths.config_path.is_file();
        let config_toml_summary = if config_toml_exists {
            std::fs::read_to_string(&paths.config_path)
                .unwrap_or_else(|e| format!("(unreadable: {e})"))
        } else {
            "Using OS defaults (no config.toml override present)".to_string()
        };

        let today = Zoned::now().date();
        let due = today.checked_add(14.days()).unwrap_or(today);

        let initial_lines = vec![LineItemInput::default_new()];
        let draft = Invoice {
            id: 0,
            seller_id: 0,
            bank_account_id: 0,
            client_id: 0,
            layout_preset_id: default_layout.id,
            output_mode: OutputMode::ZugferdEn16931,
            status: InvoiceStatus::Draft,
            prefix: "RE".to_string(),
            invoice_number: None,
            type_code: INVOICE_TYPE_CODE_STANDARD.to_string(),
            currency_code: CURRENCY_EUR.to_string(),
            issue_date: today,
            due_date: due,
            service_period_start: None,
            service_period_end: None,
            buyer_reference: None,
            buyer_order_reference: None,
            contract_reference: None,
            payment_term_days: 14,
            payment_term_text: Some("Zahlbar innerhalb von 14 Tagen ohne Abzug.".to_string()),
            skonto: None,
            prepaid_minor: 0,
            notes: Vec::new(),
            line_items: initial_lines
                .iter()
                .enumerate()
                .map(|(i, l)| l.to_line_item(i))
                .collect(),
            document_allowances_charges: Vec::new(),
            net_minor: 0,
            vat_minor: 0,
            gross_minor: 0,
            due_payable_minor: 0,
            output_path: None,
            sha256: None,
            template_version: default_layout.template_version.clone(),
            created_at: String::new(),
            finalized_at: None,
        };

        let mut app = Self {
            db,
            paths,
            config_toml_exists,
            config_toml_summary,
            last_data_version,
            external_sync_count: 0,
            active_tab: ActiveTab::Compose,
            inspector_tab: InspectorTab::InvoiceData,
            inspector_collapsed: false,
            parties_sub_tab: PartiesSubTab::Clients,
            status_banner: None,
            sellers: Vec::new(),
            banks: Vec::new(),
            clients: Vec::new(),
            layout_presets: Vec::new(),
            templates: Vec::new(),
            invoices: Vec::new(),
            batch_jobs: Vec::new(),
            latest_batch_runs: HashMap::new(),
            draft,
            issue_date_str: today.to_string(),
            due_date_str: due.to_string(),
            service_start_str: String::new(),
            service_end_str: String::new(),
            payment_term_days_str: "14".to_string(),
            skonto_enabled: false,
            skonto_days_str: "10".to_string(),
            skonto_percent_str: "2".to_string(),
            skonto_basis_str: String::new(),
            prepaid_str: "0.00".to_string(),
            line_inputs: initial_lines,
            doc_allowance_inputs: Vec::new(),
            layout_draft: default_layout,
            show_color_picker: false,
            validation: ValidationReport::default(),
            layout_error: None,
            preview_pages: Vec::new(),
            preview_page_index: 0,
            preview_zoom: 1.0,
            preview_pan: Vector::ZERO,
            din_overlay: false,
            preview_error: None,
            seller_form: SellerForm::new_empty(),
            bank_form: BankForm::new_empty(None),
            client_form: ClientForm::new_empty(),
            template_form: TemplateForm::new_empty(None, None, None, None),
            ledger_search: String::new(),
            ledger_status_filter: None,
            ledger_mode_filter: None,
            selected_ledger_invoice_id: None,
            ledger_preview: None,
            ledger_preview_page: 0,
            ledger_zoom: 1.0,
            ledger_pan: Vector::ZERO,
            ledger_preview_error: None,
            batch_job_form: BatchJobForm::new_empty(None),
            batch_period_input: default_period_key(BatchScheduleKind::Monthly),
            batch_force: false,
            last_batch_report: None,
            new_preset_name: String::new(),
        };

        app.reload_from_db();
        app.recompute_draft_and_validation();
        if render_initial_preview {
            app.refresh_compose_preview();
        }
        app
    }

    pub fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_secs(2)).map(|_| Message::PollDataVersion)
    }

    pub fn selected_seller(&self) -> Option<&SellerProfile> {
        self.sellers.iter().find(|s| s.id == self.draft.seller_id)
    }

    pub fn selected_bank(&self) -> Option<&BankAccount> {
        self.banks
            .iter()
            .find(|b| b.id == self.draft.bank_account_id)
    }

    pub fn selected_client(&self) -> Option<&Client> {
        self.clients.iter().find(|c| c.id == self.draft.client_id)
    }

    pub fn banks_for_seller(&self, seller_id: i64) -> Vec<&BankAccount> {
        self.banks
            .iter()
            .filter(|b| b.seller_id == seller_id)
            .collect()
    }

    pub fn filtered_ledger_invoices(&self) -> Vec<&Invoice> {
        let query = self.ledger_search.trim().to_lowercase();
        self.invoices
            .iter()
            .filter(|inv| {
                if let Some(status) = self.ledger_status_filter
                    && inv.status != status
                {
                    return false;
                }
                if let Some(mode) = self.ledger_mode_filter
                    && inv.output_mode != mode
                {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let num = inv
                    .invoice_number
                    .as_deref()
                    .unwrap_or("draft")
                    .to_lowercase();
                let client_name = self
                    .clients
                    .iter()
                    .find(|c| c.id == inv.client_id)
                    .map(|c| c.name.to_lowercase())
                    .unwrap_or_default();
                let date_str = inv.issue_date.to_string();
                num.contains(&query) || client_name.contains(&query) || date_str.contains(&query)
            })
            .collect()
    }

    pub fn reload_from_db(&mut self) {
        self.sellers = self.db.list_seller_profiles().unwrap_or_default();
        self.banks = db_ops::list_all_bank_accounts(&self.db).unwrap_or_default();
        self.clients = self.db.list_clients(false).unwrap_or_default();
        self.layout_presets = self.db.list_layout_presets().unwrap_or_default();
        self.templates = db_ops::list_invoice_templates(&self.db).unwrap_or_default();
        self.invoices = self
            .db
            .list_invoices(&InvoiceFilter::default())
            .unwrap_or_default();
        self.batch_jobs = self.db.list_batch_jobs().unwrap_or_default();
        self.latest_batch_runs =
            db_ops::latest_batch_runs(&self.db, &self.batch_jobs).unwrap_or_default();

        // Keep draft selections pointing to valid rows when available
        if !self.sellers.iter().any(|s| s.id == self.draft.seller_id)
            && let Some(first) = self.sellers.first()
        {
            self.draft.seller_id = first.id;
        }
        if !self
            .banks
            .iter()
            .any(|b| b.id == self.draft.bank_account_id && b.seller_id == self.draft.seller_id)
            && let Some(bank) = self
                .banks
                .iter()
                .find(|b| b.seller_id == self.draft.seller_id)
        {
            self.draft.bank_account_id = bank.id;
        }
        if !self.clients.iter().any(|c| c.id == self.draft.client_id)
            && let Some(first) = self.clients.first()
        {
            self.draft.client_id = first.id;
        }
        if !self
            .layout_presets
            .iter()
            .any(|p| p.id == self.draft.layout_preset_id)
            && let Some(first) = self.layout_presets.first()
        {
            self.draft.layout_preset_id = first.id;
            self.layout_draft = first.clone();
        }
        if self.bank_form.seller_id.is_none() {
            self.bank_form.seller_id = self.sellers.first().map(|s| s.id);
        }
        if self.template_form.seller_id.is_none() {
            self.template_form.seller_id = self.sellers.first().map(|s| s.id);
        }
        if self.template_form.bank_account_id.is_none() {
            self.template_form.bank_account_id = self.banks.first().map(|b| b.id);
        }
        if self.template_form.client_id.is_none() {
            self.template_form.client_id = self.clients.first().map(|c| c.id);
        }
        if self.template_form.layout_preset_id.is_none() {
            self.template_form.layout_preset_id = self.layout_presets.first().map(|p| p.id);
        }
        if self.batch_job_form.template_id.is_none() {
            self.batch_job_form.template_id = self.templates.first().map(|t| t.id);
        }
        if let Ok(ver) = self.db.data_version() {
            self.last_data_version = ver;
        }
    }

    pub fn recompute_draft_and_validation(&mut self) {
        self.draft.line_items = self
            .line_inputs
            .iter()
            .enumerate()
            .map(|(i, l)| l.to_line_item(i))
            .collect();
        self.draft.document_allowances_charges = self
            .doc_allowance_inputs
            .iter()
            .map(DocAllowanceInput::to_allowance_charge)
            .collect();

        self.draft.skonto = if self.skonto_enabled {
            let days = self.skonto_days_str.trim().parse::<u16>().unwrap_or(0);
            let percent =
                Decimal::from_str(self.skonto_percent_str.trim()).unwrap_or(Decimal::ZERO);
            let basis_amount =
                opt_non_empty(&self.skonto_basis_str).and_then(|s| Decimal::from_str(&s).ok());
            Some(SkontoTerm {
                days,
                percent,
                basis_amount,
            })
        } else {
            None
        };

        self.draft.prepaid_minor = Decimal::from_str(self.prepaid_str.trim())
            .ok()
            .and_then(|d| decimal_to_minor(d).ok())
            .unwrap_or(0);

        if let Ok(totals) = calculate_invoice_totals(
            &self.draft.line_items,
            &self.draft.document_allowances_charges,
            self.draft.prepaid_minor,
        ) {
            self.draft.net_minor = totals.net_minor;
            self.draft.vat_minor = totals.vat_minor;
            self.draft.gross_minor = totals.gross_minor;
            self.draft.due_payable_minor = totals.due_payable_minor;
        }

        self.layout_error = validate_layout(&self.layout_draft)
            .err()
            .map(|e| e.to_string());

        let mut report = match (
            self.selected_seller(),
            self.selected_bank(),
            self.selected_client(),
        ) {
            (Some(seller), Some(bank), Some(client)) => {
                validate_invoice(&self.draft, seller, bank, client)
            }
            (seller, bank, client) => {
                let mut r = ValidationReport::default();
                if seller.is_none() {
                    r.push_error(
                        "GUI-SELLER",
                        "seller",
                        "Create or select a SellerProfile in Clients & Sellers",
                    );
                }
                if bank.is_none() {
                    r.push_error(
                        "GUI-BANK",
                        "bank_account",
                        "Create or select a BankAccount in Clients & Sellers",
                    );
                }
                if client.is_none() {
                    r.push_error(
                        "GUI-CLIENT",
                        "client",
                        "Create or select a Client in Clients & Sellers",
                    );
                }
                r
            }
        };

        if let Some(err) = &self.layout_error {
            report.push_error("DIN-5008", "layout_preset", err.clone());
        }
        self.validation = report;
    }

    pub fn refresh_compose_preview(&mut self) {
        let (Some(seller), Some(bank), Some(client)) = (
            self.selected_seller().cloned(),
            self.selected_bank().cloned(),
            self.selected_client().cloned(),
        ) else {
            self.preview_pages.clear();
            self.preview_page_index = 0;
            self.preview_error = None;
            return;
        };

        if self.layout_error.is_some() {
            self.preview_error = self.layout_error.clone();
            return;
        }

        let doc = InvoiceDocument {
            invoice: &self.draft,
            seller: &seller,
            bank_account: &bank,
            client: &client,
            layout: &self.layout_draft,
        };
        match render_preview(
            &doc,
            &PreviewOptions {
                pixel_per_pt: PREVIEW_PIXEL_PER_PT,
                din_overlay: false,
            },
        ) {
            Ok(pages) => {
                self.preview_pages = pages.into_iter().map(CachedPage::from_rgba_page).collect();
                if self.preview_page_index >= self.preview_pages.len() {
                    self.preview_page_index = 0;
                }
                self.preview_error = None;
            }
            Err(err) => {
                self.preview_error = Some(err.to_string());
            }
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let mut needs_preview_refresh = false;

        match message {
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                if tab == ActiveTab::Compose && self.preview_pages.is_empty() {
                    needs_preview_refresh = true;
                }
            }
            Message::SelectInspectorTab(tab) => {
                self.inspector_tab = tab;
                self.inspector_collapsed = false;
            }
            Message::ToggleInspector => {
                self.inspector_collapsed = !self.inspector_collapsed;
            }
            Message::SelectPartiesSubTab(sub) => {
                self.parties_sub_tab = sub;
            }
            Message::DismissBanner => {
                self.status_banner = None;
            }

            // Preview viewport
            Message::PreviewZoomChanged(z) => {
                self.preview_zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
            }
            Message::PreviewZoomIn => {
                self.preview_zoom = (self.preview_zoom + ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
            }
            Message::PreviewZoomOut => {
                self.preview_zoom = (self.preview_zoom - ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
            }
            Message::PreviewResetView => {
                self.preview_zoom = 1.0;
                self.preview_pan = Vector::ZERO;
            }
            Message::PreviewPanChanged(pan) => {
                self.preview_pan = pan;
            }
            Message::PreviewPageSelect(idx) => {
                if idx < self.preview_pages.len() {
                    self.preview_page_index = idx;
                }
            }
            Message::ToggleDinOverlay(show) => {
                self.din_overlay = show;
            }

            // Compose: Invoice Data
            Message::SelectSeller(id) => {
                self.draft.seller_id = id;
                if let Some(bank) = self.banks.iter().find(|b| b.seller_id == id) {
                    self.draft.bank_account_id = bank.id;
                }
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SelectBankAccount(id) => {
                self.draft.bank_account_id = id;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SelectClient(id) => {
                self.draft.client_id = id;
                if let Some(client) = self.clients.iter().find(|c| c.id == id).cloned() {
                    if let Some(lw) = client.leitweg_id {
                        self.draft.buyer_reference = Some(lw);
                    }
                    self.draft.payment_term_days = client.default_payment_term_days;
                    self.payment_term_days_str = client.default_payment_term_days.to_string();
                    if let Ok(due) = self
                        .draft
                        .issue_date
                        .checked_add(i64::from(client.default_payment_term_days).days())
                    {
                        self.draft.due_date = due;
                        self.due_date_str = due.to_string();
                    }
                }
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SelectLayoutPreset(id) => {
                if let Some(preset) = self.layout_presets.iter().find(|p| p.id == id).cloned() {
                    self.draft.layout_preset_id = preset.id;
                    self.draft.template_version = preset.template_version.clone();
                    self.layout_draft = preset;
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::LoadFromTemplate(id) => {
                if let Some(tpl) = self.templates.iter().find(|t| t.id == id).cloned() {
                    self.draft.seller_id = tpl.seller_id;
                    self.draft.bank_account_id = tpl.bank_account_id;
                    self.draft.client_id = tpl.client_id;
                    self.draft.layout_preset_id = tpl.layout_preset_id;
                    if let Some(preset) = self
                        .layout_presets
                        .iter()
                        .find(|p| p.id == tpl.layout_preset_id)
                        .cloned()
                    {
                        self.layout_draft = preset;
                    }
                    self.draft.output_mode = tpl.output_mode;
                    self.draft.prefix = tpl.prefix;
                    self.draft.payment_term_days = tpl.payment_term_days;
                    self.payment_term_days_str = tpl.payment_term_days.to_string();
                    self.draft.payment_term_text = tpl.payment_term_text;
                    self.draft.buyer_reference = tpl.buyer_reference;
                    if let Some(sk) = tpl.skonto {
                        self.skonto_enabled = true;
                        self.skonto_days_str = sk.days.to_string();
                        self.skonto_percent_str = canonical_decimal_str(sk.percent);
                        self.skonto_basis_str = sk
                            .basis_amount
                            .map(canonical_decimal_str)
                            .unwrap_or_default();
                    } else {
                        self.skonto_enabled = false;
                    }
                    if !tpl.lines.is_empty() {
                        self.line_inputs = tpl
                            .lines
                            .iter()
                            .map(|l| LineItemInput {
                                name: l.name_template.clone(),
                                description: l.description_template.clone().unwrap_or_default(),
                                quantity: canonical_decimal_str(l.quantity),
                                unit_code: l.unit_code.clone(),
                                net_unit_price: canonical_decimal_str(l.net_unit_price),
                                tax_category: l.tax_category,
                                vat_rate: canonical_decimal_str(l.vat_rate),
                                discount_amount: String::new(),
                                discount_reason: String::new(),
                                charge_amount: String::new(),
                                charge_reason: String::new(),
                            })
                            .collect();
                    }
                    self.recompute_draft_and_validation();
                    self.active_tab = ActiveTab::Compose;
                    needs_preview_refresh = true;
                    self.status_banner =
                        Some((PillTone::Info, format!("Loaded template '{}'", tpl.name)));
                }
            }
            Message::SetOutputMode(mode) => {
                self.draft.output_mode = mode;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetPrefix(prefix) => {
                self.draft.prefix = prefix;
                needs_preview_refresh = true;
            }
            Message::SetIssueDate(raw) => {
                self.issue_date_str = raw.clone();
                if let Ok(d) = Date::from_str(raw.trim()) {
                    self.draft.issue_date = d;
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::SetDueDate(raw) => {
                self.due_date_str = raw.clone();
                if let Ok(d) = Date::from_str(raw.trim()) {
                    self.draft.due_date = d;
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::SetServiceStart(raw) => {
                self.service_start_str = raw.clone();
                self.draft.service_period_start = Date::from_str(raw.trim()).ok();
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetServiceEnd(raw) => {
                self.service_end_str = raw.clone();
                self.draft.service_period_end = Date::from_str(raw.trim()).ok();
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetBuyerReference(val) => {
                self.draft.buyer_reference = opt_non_empty(&val);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetOrderReference(val) => {
                self.draft.buyer_order_reference = opt_non_empty(&val);
                needs_preview_refresh = true;
            }
            Message::SetPaymentTermDays(raw) => {
                self.payment_term_days_str = raw.clone();
                if let Ok(days) = raw.trim().parse::<u16>() {
                    self.draft.payment_term_days = days;
                    if let Ok(due) = self.draft.issue_date.checked_add(i64::from(days).days()) {
                        self.draft.due_date = due;
                        self.due_date_str = due.to_string();
                    }
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::SetPaymentTermText(val) => {
                self.draft.payment_term_text = opt_non_empty(&val);
                needs_preview_refresh = true;
            }
            Message::ToggleSkonto(enabled) => {
                self.skonto_enabled = enabled;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetSkontoDays(val) => {
                self.skonto_days_str = val;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetSkontoPercent(val) => {
                self.skonto_percent_str = val;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetSkontoBasis(val) => {
                self.skonto_basis_str = val;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetPrepaidAmount(val) => {
                self.prepaid_str = val;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::AddLineItem => {
                self.line_inputs.push(LineItemInput::default_new());
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::RemoveLineItem(idx) => {
                if self.line_inputs.len() > 1 && idx < self.line_inputs.len() {
                    self.line_inputs.remove(idx);
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::UpdateLineItem(idx, field) => {
                if let Some(line) = self.line_inputs.get_mut(idx) {
                    match field {
                        LineField::Name(v) => line.name = v,
                        LineField::Description(v) => line.description = v,
                        LineField::Quantity(v) => line.quantity = v,
                        LineField::UnitCode(v) => line.unit_code = v,
                        LineField::NetUnitPrice(v) => line.net_unit_price = v,
                        LineField::TaxCategory(cat) => {
                            line.tax_category = cat;
                            if cat.requires_zero_rate() {
                                line.vat_rate = "0".to_string();
                            } else if line.vat_rate == "0" || line.vat_rate.is_empty() {
                                line.vat_rate = "19".to_string();
                            }
                        }
                        LineField::VatRate(v) => line.vat_rate = v,
                        LineField::DiscountAmount(v) => line.discount_amount = v,
                        LineField::DiscountReason(v) => line.discount_reason = v,
                        LineField::ChargeAmount(v) => line.charge_amount = v,
                        LineField::ChargeReason(v) => line.charge_reason = v,
                    }
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::AddDocAllowance(kind) => {
                self.doc_allowance_inputs
                    .push(DocAllowanceInput::default_new(kind));
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::RemoveDocAllowance(idx) => {
                if idx < self.doc_allowance_inputs.len() {
                    self.doc_allowance_inputs.remove(idx);
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::UpdateDocAllowance(idx, field) => {
                if let Some(ac) = self.doc_allowance_inputs.get_mut(idx) {
                    match field {
                        DocAllowanceField::Kind(k) => ac.kind = k,
                        DocAllowanceField::Amount(v) => ac.amount = v,
                        DocAllowanceField::Reason(v) => ac.reason = v,
                        DocAllowanceField::TaxCategory(cat) => {
                            ac.tax_category = cat;
                            if cat.requires_zero_rate() {
                                ac.vat_rate = "0".to_string();
                            } else if ac.vat_rate == "0" || ac.vat_rate.is_empty() {
                                ac.vat_rate = "19".to_string();
                            }
                        }
                        DocAllowanceField::VatRate(v) => ac.vat_rate = v,
                    }
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::FinalizeAndExport => {
                self.recompute_draft_and_validation();
                if !self.validation.is_valid() {
                    self.status_banner = Some((
                        PillTone::Err,
                        format!(
                            "Cannot finalize: {} validation error(s). {}",
                            self.validation.error_count(),
                            self.validation.summary()
                        ),
                    ));
                } else {
                    // Persist any unsaved edits to the active LayoutPreset before snapshotting
                    if self.layout_draft.id > 0 {
                        let _ = db_ops::update_layout_preset(&self.db, &self.layout_draft);
                    }
                    let out_dir = self.paths.default_output_dir.clone();
                    match finalize_and_export_draft(&mut self.db, &self.draft, &out_dir) {
                        Ok(outcome) => {
                            let inv_num = outcome
                                .invoice
                                .invoice_number
                                .clone()
                                .unwrap_or_else(|| format!("#{}", outcome.invoice.id));
                            let id = outcome.invoice.id;
                            self.reload_from_db();
                            self.selected_ledger_invoice_id = Some(id);
                            self.status_banner = Some((
                                PillTone::Ok,
                                format!("Finalized {inv_num} -> {}", outcome.output_path.display()),
                            ));
                        }
                        Err(err) => {
                            self.status_banner = Some((PillTone::Err, err));
                        }
                    }
                }
            }

            // Compose: DIN 5008 Layout
            Message::SetLetterForm(form) => {
                self.layout_draft.letter_form = form;
                clamp_layout_preset(&mut self.layout_draft);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetMarginTop(v) => {
                self.layout_draft.margin_top_mm =
                    integer_decimal(v, MARGIN_TOP_MIN_MM, MARGIN_TOP_MAX_MM);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetMarginBottom(v) => {
                self.layout_draft.margin_bottom_mm =
                    integer_decimal(v, MARGIN_BOTTOM_MIN_MM, MARGIN_BOTTOM_MAX_MM);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetMarginLeft(v) => {
                self.layout_draft.margin_left_mm =
                    integer_decimal(v, MARGIN_LEFT_MIN_MM, MARGIN_LEFT_MAX_MM);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetMarginRight(v) => {
                self.layout_draft.margin_right_mm =
                    integer_decimal(v, MARGIN_RIGHT_MIN_MM, MARGIN_RIGHT_MAX_MM);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetFontFamily(family) => {
                self.layout_draft.font_family = family;
                needs_preview_refresh = true;
            }
            Message::SetFontSize(v) => {
                self.layout_draft.font_size_pt =
                    half_step_decimal(v, FONT_SIZE_MIN_PT, FONT_SIZE_MAX_PT);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::PickFontRegular => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Fonts (TTF/OTF)", &["ttf", "otf"])
                    .pick_file()
                {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        self.layout_draft.font_family = stem.to_string();
                    }
                    self.layout_draft.font_regular_path = Some(path.to_string_lossy().to_string());
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::ClearFontRegular => {
                self.layout_draft.font_regular_path = None;
                self.layout_draft.font_bold_path = None;
                self.layout_draft.font_family = "Liberation Sans".to_string();
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::PickFontBold => {
                if self.layout_draft.font_regular_path.is_none() {
                    self.status_banner = Some((
                        PillTone::Warn,
                        "Select a Regular font TTF/OTF before choosing a Bold variant.".to_string(),
                    ));
                } else if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Fonts (TTF/OTF)", &["ttf", "otf"])
                    .pick_file()
                {
                    self.layout_draft.font_bold_path = Some(path.to_string_lossy().to_string());
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::ClearFontBold => {
                self.layout_draft.font_bold_path = None;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetAccentColorHex(hex) => {
                self.layout_draft.accent_color_hex = hex;
                self.recompute_draft_and_validation();
                if self.layout_error.is_none() {
                    needs_preview_refresh = true;
                }
            }
            Message::OpenColorPicker => {
                self.show_color_picker = true;
            }
            Message::CancelColorPicker => {
                self.show_color_picker = false;
            }
            Message::SubmitColorPicker(color) => {
                self.show_color_picker = false;
                self.layout_draft.accent_color_hex = format_hex_color(color);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::PickLogo => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Logo (PNG/SVG)", &["png", "svg"])
                    .pick_file()
                {
                    self.layout_draft.logo_path = Some(path.to_string_lossy().to_string());
                    self.recompute_draft_and_validation();
                    needs_preview_refresh = true;
                }
            }
            Message::ClearLogo => {
                self.layout_draft.logo_path = None;
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetLogoMaxHeight(v) => {
                let max_h = max_logo_height_mm(self.layout_draft.letter_form);
                self.layout_draft.logo_max_height_mm =
                    integer_decimal(v, LOGO_HEIGHT_MIN_MM, max_h);
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetColumnPct(idx, val) => {
                let cols = set_column_pct(
                    [
                        self.layout_draft.col_description_pct,
                        self.layout_draft.col_quantity_pct,
                        self.layout_draft.col_unit_price_pct,
                        self.layout_draft.col_total_pct,
                    ],
                    idx,
                    val,
                );
                self.layout_draft.col_description_pct = cols[0];
                self.layout_draft.col_quantity_pct = cols[1];
                self.layout_draft.col_unit_price_pct = cols[2];
                self.layout_draft.col_total_pct = cols[3];
                self.recompute_draft_and_validation();
                needs_preview_refresh = true;
            }
            Message::SetHeaderText(val) => {
                self.layout_draft.header_text = opt_non_empty(&val);
                needs_preview_refresh = true;
            }
            Message::SetFooterText(val) => {
                self.layout_draft.footer_text = opt_non_empty(&val);
                needs_preview_refresh = true;
            }
            Message::SetPaymentNote(val) => {
                self.layout_draft.payment_note = opt_non_empty(&val);
                needs_preview_refresh = true;
            }
            Message::ToggleFoldMarks(show) => {
                self.layout_draft.show_fold_marks = show;
                needs_preview_refresh = true;
            }
            Message::SaveCurrentLayoutPreset => {
                clamp_layout_preset(&mut self.layout_draft);
                let res = if self.layout_draft.id > 0 {
                    db_ops::update_layout_preset(&self.db, &self.layout_draft)
                } else {
                    self.db
                        .create_layout_preset(&self.layout_draft)
                        .map(|id| self.layout_draft.id = id)
                };
                match res {
                    Ok(()) => {
                        self.reload_from_db();
                        self.status_banner = Some((
                            PillTone::Ok,
                            format!("Saved LayoutPreset '{}'", self.layout_draft.name),
                        ));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }

            // Clients & Sellers CRUD
            Message::EditSeller(id) => {
                self.seller_form =
                    match id.and_then(|sid| self.sellers.iter().find(|s| s.id == sid)) {
                        Some(p) => SellerForm::from_profile(p),
                        None => SellerForm::new_empty(),
                    };
            }
            Message::UpdateSellerForm(field) => match field {
                SellerField::Name(v) => self.seller_form.name = v,
                SellerField::Subtitle(v) => self.seller_form.subtitle = v,
                SellerField::Street(v) => self.seller_form.street = v,
                SellerField::PostalCode(v) => self.seller_form.postal_code = v,
                SellerField::City(v) => self.seller_form.city = v,
                SellerField::CountryCode(v) => self.seller_form.country_code = v.to_uppercase(),
                SellerField::VatId(v) => self.seller_form.vat_id = v,
                SellerField::TaxNumber(v) => self.seller_form.tax_number = v,
                SellerField::ContactName(v) => self.seller_form.contact_name = v,
                SellerField::ContactPhone(v) => self.seller_form.contact_phone = v,
                SellerField::ContactEmail(v) => self.seller_form.contact_email = v,
                SellerField::ElectronicScheme(v) => self.seller_form.electronic_scheme = v,
                SellerField::ElectronicValue(v) => self.seller_form.electronic_value = v,
                SellerField::IsDefault(v) => self.seller_form.is_default = v,
            },
            Message::SaveSeller => {
                let f = &self.seller_form;
                let contact = if !f.contact_name.trim().is_empty()
                    || !f.contact_phone.trim().is_empty()
                    || !f.contact_email.trim().is_empty()
                {
                    Some(SellerContact {
                        name: f.contact_name.trim().to_string(),
                        phone: f.contact_phone.trim().to_string(),
                        email: f.contact_email.trim().to_string(),
                    })
                } else {
                    None
                };
                let electronic_address =
                    opt_non_empty(&f.electronic_value).map(|value| ElectronicAddress {
                        scheme_id: opt_non_empty(&f.electronic_scheme)
                            .unwrap_or_else(|| "EM".to_string()),
                        value,
                    });
                let profile = SellerProfile {
                    id: f.editing_id.unwrap_or(0),
                    name: f.name.trim().to_string(),
                    subtitle: opt_non_empty(&f.subtitle),
                    address: PostalAddress {
                        street: f.street.trim().to_string(),
                        additional_line: None,
                        postal_code: f.postal_code.trim().to_string(),
                        city: f.city.trim().to_string(),
                        country_code: f.country_code.trim().to_uppercase(),
                    },
                    vat_id: opt_non_empty(&f.vat_id),
                    tax_number: opt_non_empty(&f.tax_number),
                    contact,
                    electronic_address,
                    is_default: f.is_default,
                };
                let res = if profile.id > 0 {
                    self.db.update_seller_profile(&profile).map(|()| profile.id)
                } else {
                    self.db.create_seller_profile(&profile)
                };
                match res {
                    Ok(id) => {
                        self.reload_from_db();
                        self.draft.seller_id = id;
                        self.seller_form = SellerForm::new_empty();
                        self.recompute_draft_and_validation();
                        needs_preview_refresh = true;
                        self.status_banner =
                            Some((PillTone::Ok, "Saved SellerProfile".to_string()));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }

            Message::EditBank(id) => {
                self.bank_form = match id.and_then(|bid| self.banks.iter().find(|b| b.id == bid)) {
                    Some(b) => BankForm::from_account(b),
                    None => BankForm::new_empty(self.sellers.first().map(|s| s.id)),
                };
            }
            Message::UpdateBankForm(field) => match field {
                BankField::SellerId(id) => self.bank_form.seller_id = Some(id),
                BankField::BankName(v) => self.bank_form.bank_name = v,
                BankField::AccountHolder(v) => self.bank_form.account_holder = v,
                BankField::Iban(v) => self.bank_form.iban = v,
                BankField::Bic(v) => self.bank_form.bic = v,
                BankField::IsDefault(v) => self.bank_form.is_default = v,
            },
            Message::SaveBank => {
                let Some(seller_id) = self.bank_form.seller_id else {
                    self.status_banner = Some((
                        PillTone::Err,
                        "Select a SellerProfile before saving a BankAccount".to_string(),
                    ));
                    return Task::none();
                };
                let account = BankAccount {
                    id: self.bank_form.editing_id.unwrap_or(0),
                    seller_id,
                    bank_name: self.bank_form.bank_name.trim().to_string(),
                    account_holder: self.bank_form.account_holder.trim().to_string(),
                    iban: self
                        .bank_form
                        .iban
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect::<String>()
                        .to_uppercase(),
                    bic: opt_non_empty(&self.bank_form.bic).map(|b| b.to_uppercase()),
                    is_default: self.bank_form.is_default,
                };
                let res = if account.id > 0 {
                    db_ops::update_bank_account(&self.db, &account).map(|()| account.id)
                } else {
                    self.db.create_bank_account(&account)
                };
                match res {
                    Ok(id) => {
                        self.reload_from_db();
                        self.draft.bank_account_id = id;
                        self.bank_form = BankForm::new_empty(Some(seller_id));
                        self.recompute_draft_and_validation();
                        needs_preview_refresh = true;
                        self.status_banner = Some((PillTone::Ok, "Saved BankAccount".to_string()));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }

            Message::EditClient(id) => {
                self.client_form =
                    match id.and_then(|cid| self.clients.iter().find(|c| c.id == cid)) {
                        Some(c) => ClientForm::from_client(c),
                        None => ClientForm::new_empty(),
                    };
            }
            Message::UpdateClientForm(field) => match field {
                ClientField::Name(v) => self.client_form.name = v,
                ClientField::Street(v) => self.client_form.street = v,
                ClientField::PostalCode(v) => self.client_form.postal_code = v,
                ClientField::City(v) => self.client_form.city = v,
                ClientField::CountryCode(v) => self.client_form.country_code = v.to_uppercase(),
                ClientField::VatId(v) => self.client_form.vat_id = v,
                ClientField::LeitwegId(v) => self.client_form.leitweg_id = v,
                ClientField::ElectronicScheme(v) => self.client_form.electronic_scheme = v,
                ClientField::ElectronicValue(v) => self.client_form.electronic_value = v,
                ClientField::DefaultUnitPrice(v) => self.client_form.default_unit_price = v,
                ClientField::DefaultTaxCategory(cat) => {
                    self.client_form.default_tax_category = cat;
                    if cat.requires_zero_rate() {
                        self.client_form.default_vat_rate = "0".to_string();
                    }
                }
                ClientField::DefaultVatRate(v) => self.client_form.default_vat_rate = v,
                ClientField::DefaultPaymentTermDays(v) => {
                    self.client_form.default_payment_term_days = v;
                }
            },
            Message::SaveClient => {
                let f = &self.client_form;
                let electronic_address =
                    opt_non_empty(&f.electronic_value).map(|value| ElectronicAddress {
                        scheme_id: opt_non_empty(&f.electronic_scheme)
                            .unwrap_or_else(|| "EM".to_string()),
                        value,
                    });
                let client = Client {
                    id: f.editing_id.unwrap_or(0),
                    name: f.name.trim().to_string(),
                    address: PostalAddress {
                        street: f.street.trim().to_string(),
                        additional_line: None,
                        postal_code: f.postal_code.trim().to_string(),
                        city: f.city.trim().to_string(),
                        country_code: f.country_code.trim().to_uppercase(),
                    },
                    vat_id: opt_non_empty(&f.vat_id),
                    leitweg_id: opt_non_empty(&f.leitweg_id),
                    electronic_address,
                    default_unit_price: opt_non_empty(&f.default_unit_price)
                        .and_then(|s| Decimal::from_str(&s).ok()),
                    default_tax_category: f.default_tax_category,
                    default_vat_rate: Decimal::from_str(f.default_vat_rate.trim())
                        .unwrap_or(Decimal::from(19)),
                    default_payment_term_days: f
                        .default_payment_term_days
                        .trim()
                        .parse::<u16>()
                        .unwrap_or(14),
                    archived_at: None,
                };
                let res = if client.id > 0 {
                    db_ops::update_client(&self.db, &client).map(|()| client.id)
                } else {
                    self.db.create_client(&client)
                };
                match res {
                    Ok(id) => {
                        self.reload_from_db();
                        self.draft.client_id = id;
                        self.client_form = ClientForm::new_empty();
                        self.recompute_draft_and_validation();
                        needs_preview_refresh = true;
                        self.status_banner = Some((PillTone::Ok, "Saved Client".to_string()));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }
            Message::ArchiveClient(id) => match self.db.archive_client(id) {
                Ok(()) => {
                    self.reload_from_db();
                    self.recompute_draft_and_validation();
                    self.status_banner = Some((PillTone::Info, "Archived Client".to_string()));
                }
                Err(err) => {
                    self.status_banner = Some((PillTone::Err, err.to_string()));
                }
            },

            Message::EditTemplate(id) => {
                self.template_form =
                    match id.and_then(|tid| self.templates.iter().find(|t| t.id == tid)) {
                        Some(t) => TemplateForm::from_template(t),
                        None => TemplateForm::new_empty(
                            self.sellers.first().map(|s| s.id),
                            self.banks.first().map(|b| b.id),
                            self.clients.first().map(|c| c.id),
                            self.layout_presets.first().map(|p| p.id),
                        ),
                    };
            }
            Message::UpdateTemplateForm(field) => match field {
                TemplateField::Name(v) => self.template_form.name = v,
                TemplateField::SellerId(id) => self.template_form.seller_id = Some(id),
                TemplateField::BankAccountId(id) => self.template_form.bank_account_id = Some(id),
                TemplateField::ClientId(id) => self.template_form.client_id = Some(id),
                TemplateField::LayoutPresetId(id) => self.template_form.layout_preset_id = Some(id),
                TemplateField::OutputMode(m) => self.template_form.output_mode = m,
                TemplateField::Prefix(v) => self.template_form.prefix = v,
                TemplateField::PaymentTermDays(v) => self.template_form.payment_term_days = v,
                TemplateField::BuyerReference(v) => self.template_form.buyer_reference = v,
                TemplateField::LineNameTemplate(v) => self.template_form.line_name_template = v,
                TemplateField::LineQuantity(v) => self.template_form.line_quantity = v,
                TemplateField::LineUnitCode(v) => self.template_form.line_unit_code = v,
                TemplateField::LineUnitPrice(v) => self.template_form.line_unit_price = v,
                TemplateField::LineTaxCategory(cat) => {
                    self.template_form.line_tax_category = cat;
                    if cat.requires_zero_rate() {
                        self.template_form.line_vat_rate = "0".to_string();
                    }
                }
                TemplateField::LineVatRate(v) => self.template_form.line_vat_rate = v,
            },
            Message::SaveTemplate => {
                let f = &self.template_form;
                let (Some(seller_id), Some(bank_id), Some(client_id), Some(layout_id)) = (
                    f.seller_id,
                    f.bank_account_id,
                    f.client_id,
                    f.layout_preset_id,
                ) else {
                    self.status_banner = Some((
                        PillTone::Err,
                        "InvoiceTemplate requires Seller, BankAccount, Client, and LayoutPreset"
                            .to_string(),
                    ));
                    return Task::none();
                };
                let tpl = InvoiceTemplate {
                    id: f.editing_id.unwrap_or(0),
                    name: f.name.trim().to_string(),
                    seller_id,
                    bank_account_id: bank_id,
                    client_id,
                    layout_preset_id: layout_id,
                    output_mode: f.output_mode,
                    prefix: f.prefix.trim().to_string(),
                    payment_term_days: f.payment_term_days.trim().parse::<u16>().unwrap_or(14),
                    payment_term_text: None,
                    skonto: None,
                    buyer_reference: opt_non_empty(&f.buyer_reference),
                    lines: vec![TemplateLineItem {
                        id: 0,
                        sort_order: 0,
                        name_template: f.line_name_template.trim().to_string(),
                        description_template: None,
                        quantity: Decimal::from_str(f.line_quantity.trim()).unwrap_or(Decimal::ONE),
                        unit_code: f.line_unit_code.trim().to_string(),
                        net_unit_price: Decimal::from_str(f.line_unit_price.trim())
                            .unwrap_or(Decimal::ZERO),
                        base_quantity: Decimal::ONE,
                        tax_category: f.line_tax_category,
                        vat_rate: Decimal::from_str(f.line_vat_rate.trim())
                            .unwrap_or(Decimal::ZERO),
                    }],
                };
                let res = if tpl.id > 0 {
                    db_ops::update_invoice_template(&self.db, &tpl).map(|()| tpl.id)
                } else {
                    self.db.create_invoice_template(&tpl)
                };
                match res {
                    Ok(_) => {
                        self.reload_from_db();
                        self.template_form = TemplateForm::new_empty(
                            Some(seller_id),
                            Some(bank_id),
                            Some(client_id),
                            Some(layout_id),
                        );
                        self.status_banner =
                            Some((PillTone::Ok, "Saved InvoiceTemplate".to_string()));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }

            // Ledger
            Message::LedgerSearchChanged(q) => {
                self.ledger_search = q;
            }
            Message::LedgerStatusFilterChanged(status) => {
                self.ledger_status_filter = status;
            }
            Message::LedgerModeFilterChanged(mode) => {
                self.ledger_mode_filter = mode;
            }
            Message::LedgerSelectInvoice(id) => {
                self.selected_ledger_invoice_id = Some(id);
                self.ledger_preview_page = 0;
                self.ledger_zoom = 1.0;
                self.ledger_pan = Vector::ZERO;
                self.load_selected_ledger_preview(id);
            }
            Message::LedgerPreviewZoomChanged(z) => {
                self.ledger_zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
            }
            Message::LedgerPreviewPanChanged(pan) => {
                self.ledger_pan = pan;
            }
            Message::LedgerPreviewPageSelect(idx) => {
                if let Some(lp) = &self.ledger_preview
                    && idx < lp.pages.len()
                {
                    self.ledger_preview_page = idx;
                }
            }
            Message::LedgerPreviewReset => {
                self.ledger_zoom = 1.0;
                self.ledger_pan = Vector::ZERO;
            }
            Message::LedgerOpenInOsViewer(id) => {
                if let Some(inv) = self.invoices.iter().find(|i| i.id == id) {
                    if let Some(path) = &inv.output_path {
                        match open::that(path) {
                            Ok(()) => {
                                self.status_banner =
                                    Some((PillTone::Info, format!("Opened {path} in OS viewer")));
                            }
                            Err(err) => {
                                self.status_banner =
                                    Some((PillTone::Err, format!("Failed to open {path}: {err}")));
                            }
                        }
                    } else {
                        self.status_banner = Some((
                            PillTone::Warn,
                            "Invoice has no recorded output_path; use Re-export first.".to_string(),
                        ));
                    }
                }
            }
            Message::LedgerReexport(id) => {
                if let Some(inv) = self.invoices.iter().find(|i| i.id == id).cloned() {
                    match self.db.get_invoice_snapshot(id) {
                        Ok(snapshot) => {
                            let ext = match inv.output_mode {
                                OutputMode::XRechnungXml => "xml",
                                OutputMode::ZugferdEn16931 | OutputMode::ZugferdXRechnung => "pdf",
                            };
                            let default_name = format!(
                                "{}.{ext}",
                                inv.invoice_number
                                    .as_deref()
                                    .unwrap_or(&format!("invoice-{id}"))
                            );
                            if let Some(dest) = rfd::FileDialog::new()
                                .set_file_name(&default_name)
                                .save_file()
                            {
                                match reexport_finalized_invoice(&inv, &snapshot, &dest) {
                                    Ok(sha) => {
                                        self.status_banner = Some((
                                            PillTone::Ok,
                                            format!(
                                                "Re-exported to {} (sha256: {}...)",
                                                dest.display(),
                                                &sha[..12]
                                            ),
                                        ));
                                    }
                                    Err(err) => {
                                        self.status_banner = Some((PillTone::Err, err));
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            self.status_banner = Some((
                                PillTone::Err,
                                format!("No InvoiceSnapshot found for invoice #{id}: {err}"),
                            ));
                        }
                    }
                }
            }

            // Batch Jobs
            Message::EditBatchJob(id) => {
                self.batch_job_form =
                    match id.and_then(|jid| self.batch_jobs.iter().find(|j| j.id == jid)) {
                        Some(j) => BatchJobForm::from_job(j),
                        None => BatchJobForm::new_empty(self.templates.first().map(|t| t.id)),
                    };
            }
            Message::UpdateBatchJobForm(field) => match field {
                BatchFormField::Name(v) => self.batch_job_form.name = v,
                BatchFormField::TemplateId(id) => self.batch_job_form.template_id = Some(id),
                BatchFormField::ScheduleKind(k) => self.batch_job_form.schedule_kind = k,
                BatchFormField::DefaultQuantity(v) => self.batch_job_form.default_quantity = v,
                BatchFormField::OutputDirOverride(v) => self.batch_job_form.output_dir_override = v,
                BatchFormField::Enabled(v) => self.batch_job_form.enabled = v,
            },
            Message::SaveBatchJob => {
                let Some(template_id) = self.batch_job_form.template_id else {
                    self.status_banner = Some((
                        PillTone::Err,
                        "Select an InvoiceTemplate before saving a BatchJob".to_string(),
                    ));
                    return Task::none();
                };
                let job = BatchJob {
                    id: self.batch_job_form.editing_id.unwrap_or(0),
                    name: self.batch_job_form.name.trim().to_string(),
                    template_id,
                    enabled: self.batch_job_form.enabled,
                    schedule_kind: self.batch_job_form.schedule_kind,
                    schedule_expr: None,
                    default_quantity: opt_non_empty(&self.batch_job_form.default_quantity)
                        .and_then(|s| Decimal::from_str(&s).ok()),
                    output_dir_override: opt_non_empty(&self.batch_job_form.output_dir_override),
                    updated_at: Timestamp::now().to_string(),
                };
                let res = if job.id > 0 {
                    db_ops::update_batch_job(&self.db, &job).map(|()| job.id)
                } else {
                    self.db.create_batch_job(&job)
                };
                match res {
                    Ok(_) => {
                        self.reload_from_db();
                        self.batch_job_form = BatchJobForm::new_empty(Some(template_id));
                        self.status_banner = Some((PillTone::Ok, "Saved BatchJob".to_string()));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }
            Message::ToggleBatchJobEnabled(id, enabled) => {
                match db_ops::set_batch_job_enabled(&self.db, id, enabled) {
                    Ok(()) => {
                        self.reload_from_db();
                        self.status_banner = Some((
                            PillTone::Info,
                            format!(
                                "BatchJob #{id} {}",
                                if enabled { "enabled" } else { "paused" }
                            ),
                        ));
                    }
                    Err(err) => {
                        self.status_banner = Some((PillTone::Err, err.to_string()));
                    }
                }
            }
            Message::SetBatchPeriodKey(p) => {
                self.batch_period_input = p;
            }
            Message::ToggleBatchForce(f) => {
                self.batch_force = f;
            }
            Message::DryRunBatchJob(id) => {
                if let Some(job) = self.batch_jobs.iter().find(|j| j.id == id).cloned() {
                    let period = opt_non_empty(&self.batch_period_input)
                        .unwrap_or_else(|| default_period_key(job.schedule_kind));
                    let report = dry_run_batch_job(&self.db, &job, &period);
                    let tone = if report.ok {
                        PillTone::Ok
                    } else {
                        PillTone::Err
                    };
                    self.status_banner = Some((tone, report.summary.clone()));
                    self.last_batch_report = Some(report);
                }
            }
            Message::RunBatchJobNow(id) => {
                if let Some(job) = self.batch_jobs.iter().find(|j| j.id == id).cloned() {
                    let period = opt_non_empty(&self.batch_period_input)
                        .unwrap_or_else(|| default_period_key(job.schedule_kind));
                    let out_dir = self.paths.default_output_dir.clone();
                    let report =
                        run_batch_job_now(&mut self.db, &job, &period, self.batch_force, &out_dir);
                    self.reload_from_db();
                    let tone = if report.ok {
                        PillTone::Ok
                    } else if report.skipped {
                        PillTone::Warn
                    } else {
                        PillTone::Err
                    };
                    self.status_banner = Some((tone, report.summary.clone()));
                    self.last_batch_report = Some(report);
                }
            }

            // Settings & Freshness
            Message::BackupDatabase => {
                if let Some(dest) = rfd::FileDialog::new()
                    .set_file_name("erechnung-backup.db")
                    .add_filter("SQLite database", &["db", "sqlite"])
                    .save_file()
                {
                    match self.db.vacuum_into(&dest) {
                        Ok(()) => {
                            self.status_banner = Some((
                                PillTone::Ok,
                                format!("Live VACUUM INTO backup saved to {}", dest.display()),
                            ));
                        }
                        Err(err) => {
                            self.status_banner = Some((PillTone::Err, err.to_string()));
                        }
                    }
                }
            }
            Message::ImportLegacyJson => {
                if let Some(cfg_path) = rfd::FileDialog::new()
                    .set_title("Select legacy config.json")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    let sibling_state = cfg_path.parent().map(|p| p.join("state.json"));
                    let state_path = match sibling_state {
                        Some(p) if p.is_file() => Some(p),
                        _ => rfd::FileDialog::new()
                            .set_title("Optional: Select legacy state.json (Cancel to skip)")
                            .add_filter("JSON", &["json"])
                            .pick_file(),
                    };
                    match import_legacy_json_files(&mut self.db, &cfg_path, state_path.as_deref()) {
                        Ok(summary) => {
                            self.reload_from_db();
                            self.recompute_draft_and_validation();
                            needs_preview_refresh = true;
                            self.status_banner = Some((
                                PillTone::Ok,
                                format!(
                                    "Imported legacy JSON: {} sequence(s), {} billed month(s)",
                                    summary.sequences_imported, summary.billed_months_imported
                                ),
                            ));
                        }
                        Err(err) => {
                            self.status_banner = Some((PillTone::Err, err.to_string()));
                        }
                    }
                }
            }
            Message::SetNewPresetName(name) => {
                self.new_preset_name = name;
            }
            Message::SaveLayoutPresetAsNew => {
                let name = self.new_preset_name.trim().to_string();
                if name.is_empty() {
                    self.status_banner = Some((
                        PillTone::Warn,
                        "Enter a name for the new LayoutPreset".to_string(),
                    ));
                } else {
                    let mut preset = self.layout_draft.clone();
                    preset.id = 0;
                    preset.name = name.clone();
                    preset.is_default = false;
                    clamp_layout_preset(&mut preset);
                    match self.db.create_layout_preset(&preset) {
                        Ok(id) => {
                            self.new_preset_name.clear();
                            self.reload_from_db();
                            self.draft.layout_preset_id = id;
                            if let Some(p) =
                                self.layout_presets.iter().find(|p| p.id == id).cloned()
                            {
                                self.layout_draft = p;
                            }
                            self.status_banner =
                                Some((PillTone::Ok, format!("Created LayoutPreset '{name}'")));
                        }
                        Err(err) => {
                            self.status_banner = Some((PillTone::Err, err.to_string()));
                        }
                    }
                }
            }
            Message::SetDefaultLayoutPreset(id) => {
                if let Some(mut preset) = self.layout_presets.iter().find(|p| p.id == id).cloned() {
                    preset.is_default = true;
                    match db_ops::update_layout_preset(&self.db, &preset) {
                        Ok(()) => {
                            self.reload_from_db();
                            self.status_banner = Some((
                                PillTone::Ok,
                                format!("'{}' is now the default LayoutPreset", preset.name),
                            ));
                        }
                        Err(err) => {
                            self.status_banner = Some((PillTone::Err, err.to_string()));
                        }
                    }
                }
            }
            Message::PollDataVersion => {
                if let Ok(ver) = self.db.data_version()
                    && ver != self.last_data_version
                {
                    self.last_data_version = ver;
                    self.external_sync_count += 1;
                    self.reload_from_db();
                    self.recompute_draft_and_validation();
                    self.status_banner = Some((
                        PillTone::Info,
                        "Detected external database update (CLI write) and refreshed views."
                            .to_string(),
                    ));
                }
            }
        }

        if needs_preview_refresh {
            self.refresh_compose_preview();
        }
        Task::none()
    }

    pub fn load_selected_ledger_preview(&mut self, invoice_id: i64) {
        let Some(inv) = self.invoices.iter().find(|i| i.id == invoice_id).cloned() else {
            self.ledger_preview = None;
            self.ledger_preview_error = Some("Invoice not found".to_string());
            return;
        };
        match self.db.get_invoice_snapshot(invoice_id) {
            Ok(snapshot) => match load_ledger_preview(&inv, &snapshot, PREVIEW_PIXEL_PER_PT) {
                Ok(preview) => {
                    self.ledger_preview = Some(preview);
                    self.ledger_preview_error = None;
                }
                Err(err) => {
                    self.ledger_preview = None;
                    self.ledger_preview_error = Some(err);
                }
            },
            Err(err) => {
                self.ledger_preview = None;
                self.ledger_preview_error = Some(format!(
                    "Preview requires a finalized InvoiceSnapshot: {err}"
                ));
            }
        }
    }

    pub fn accent_color(&self) -> Color {
        parse_hex_color(&self.layout_draft.accent_color_hex)
            .unwrap_or(Color::from_rgb8(0x1F, 0x4E, 0x79))
    }

    pub fn format_eur_minor(minor: i64) -> String {
        format!("{:.2} EUR", minor_to_decimal(minor))
    }
}

fn opt_non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
