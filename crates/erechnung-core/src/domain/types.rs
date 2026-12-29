use jiff::civil::Date;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::domain::money::{format_amount_2dp, format_rate, round_money};
use crate::error::{CoreError, CoreResult};

/// Only EUR is supported in v1.
pub const CURRENCY_EUR: &str = "EUR";

/// UNTDID 1001 Standard Invoice type code (`BT-3`).
pub const INVOICE_TYPE_CODE_STANDARD: &str = "380";

/// SEPA credit transfer payment means code (`BT-81`).
pub const PAYMENT_MEANS_SEPA_CREDIT_TRANSFER: &str = "58";

/// ZUGFeRD 2.3 / Factur-X 1.07 EN 16931 `BT-24` guideline identifier.
pub const BT24_ZUGFERD_EN16931: &str = "urn:cen.eu:en16931:2017";

/// XRechnung 3.0 CIUS `BT-24` guideline identifier.
pub const BT24_XRECHNUNG_30: &str =
    "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0";

/// Recommended Peppol / XRechnung 3.0 `BT-23` business process identifier.
pub const BT23_PEPPOL_BILLING: &str = "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0";

/// Default German §19 UStG Kleinunternehmer exemption text (`BT-120`).
pub const KLEINUNTERNEHMER_EXEMPTION_TEXT: &str =
    "Gemäß § 19 UStG wird keine Umsatzsteuer berechnet.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostalAddress {
    pub street: String,
    pub additional_line: Option<String>,
    pub postal_code: String,
    pub city: String,
    /// ISO 3166-1 alpha-2 uppercase country code (e.g. "DE").
    pub country_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElectronicAddress {
    /// CEF EAS scheme identifier (e.g. "EM" for email, "0204" for German Leitweg-ID).
    pub scheme_id: String,
    pub value: String,
}

impl ElectronicAddress {
    pub fn email(value: impl Into<String>) -> Self {
        Self {
            scheme_id: "EM".to_string(),
            value: value.into(),
        }
    }

    pub fn leitweg_id(value: impl Into<String>) -> Self {
        Self {
            scheme_id: "0204".to_string(),
            value: value.into(),
        }
    }
}

/// Seller contact (`BG-6`: `BT-41`, `BT-42`, `BT-43`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SellerContact {
    pub name: String,
    pub phone: String,
    pub email: String,
}

/// Issuing business identity (**SellerProfile**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SellerProfile {
    pub id: i64,
    pub name: String,
    pub subtitle: Option<String>,
    pub address: PostalAddress,
    /// USt-IdNr. (`BT-31`, `schemeID="VA"`).
    pub vat_id: Option<String>,
    /// Steuernummer (`BT-32`, `schemeID="FC"`).
    pub tax_number: Option<String>,
    pub contact: Option<SellerContact>,
    /// Electronic address (`BT-34`, mandatory in XRechnung 3.0).
    pub electronic_address: Option<ElectronicAddress>,
    pub is_default: bool,
}

/// SEPA payment account (**BankAccount**) belonging to a **SellerProfile**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankAccount {
    pub id: i64,
    pub seller_id: i64,
    pub bank_name: String,
    pub account_holder: String,
    pub iban: String,
    pub bic: Option<String>,
    pub is_default: bool,
}

/// Receiving business or public-sector organization (**Client**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub address: PostalAddress,
    /// Buyer VAT ID (`BT-48`, `schemeID="VA"`).
    pub vat_id: Option<String>,
    /// B2G Leitweg-ID (`BT-10` BuyerReference).
    pub leitweg_id: Option<String>,
    /// Buyer electronic address (`BT-49`, mandatory in XRechnung 3.0).
    pub electronic_address: Option<ElectronicAddress>,
    pub default_unit_price: Option<Decimal>,
    pub default_tax_category: TaxCategory,
    pub default_vat_rate: Decimal,
    pub default_payment_term_days: u16,
    pub archived_at: Option<String>,
}

/// DIN 5008 letterhead form, fixing the address window position on the first page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LetterForm {
    /// Address window starts 27 mm below the top edge.
    A,
    /// Address window starts 45 mm below the top edge.
    #[default]
    B,
}

impl LetterForm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "A" => Ok(Self::A),
            "B" => Ok(Self::B),
            other => Err(CoreError::InvalidCode {
                kind: "LetterForm",
                value: other.to_string(),
            }),
        }
    }
}

/// Named DIN 5008 visual presentation parameters (**LayoutPreset**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Snapshots stored before a field existed must keep deserializing.
#[serde(default)]
pub struct LayoutPreset {
    pub id: i64,
    pub name: String,
    pub is_default: bool,
    pub template_version: String,
    pub margin_top_mm: Decimal,
    pub margin_bottom_mm: Decimal,
    pub margin_left_mm: Decimal,
    pub margin_right_mm: Decimal,
    pub font_family: String,
    pub font_size_pt: Decimal,
    pub accent_color_hex: String,
    pub logo_path: Option<String>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub col_description_pct: u8,
    pub col_quantity_pct: u8,
    pub col_unit_price_pct: u8,
    pub col_total_pct: u8,
    pub letter_form: LetterForm,
    pub logo_max_height_mm: Decimal,
    /// Custom text printed next to the payment details.
    pub payment_note: Option<String>,
    pub show_fold_marks: bool,
    /// User-supplied TTF/OTF providing `font_family`; `None` uses the bundled font.
    pub font_regular_path: Option<String>,
    pub font_bold_path: Option<String>,
}

impl Default for LayoutPreset {
    fn default() -> Self {
        Self {
            id: 0,
            name: "DIN 5008 Standard".to_string(),
            is_default: true,
            template_version: "1.0.0".to_string(),
            margin_top_mm: Decimal::from(20),
            margin_bottom_mm: Decimal::from(20),
            margin_left_mm: Decimal::from(25),
            margin_right_mm: Decimal::from(20),
            font_family: "Liberation Sans".to_string(),
            font_size_pt: Decimal::from(10),
            accent_color_hex: "#1F4E79".to_string(),
            logo_path: None,
            header_text: None,
            footer_text: None,
            col_description_pct: 52,
            col_quantity_pct: 14,
            col_unit_price_pct: 16,
            col_total_pct: 18,
            letter_form: LetterForm::default(),
            logo_max_height_mm: Decimal::from(20),
            payment_note: None,
            show_fold_marks: true,
            font_regular_path: None,
            font_bold_path: None,
        }
    }
}

/// E-invoice output format (**OutputMode**).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OutputMode {
    /// ZUGFeRD 2.3 EN 16931 PDF/A-3b with embedded `factur-x.xml`.
    ZugferdEn16931,
    /// Standalone XRechnung 3.0 UN/CEFACT CII D16B XML.
    XRechnungXml,
    /// ZUGFeRD 2.3 XRechnung PDF/A-3b with embedded `xrechnung.xml`.
    ZugferdXRechnung,
}

impl OutputMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZugferdEn16931 => "zugferd_en16931",
            Self::XRechnungXml => "xrechnung_xml",
            Self::ZugferdXRechnung => "zugferd_xrechnung",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "zugferd_en16931" => Ok(Self::ZugferdEn16931),
            "xrechnung_xml" => Ok(Self::XRechnungXml),
            "zugferd_xrechnung" => Ok(Self::ZugferdXRechnung),
            other => Err(CoreError::InvalidCode {
                kind: "OutputMode",
                value: other.to_string(),
            }),
        }
    }

    pub fn is_xrechnung(self) -> bool {
        matches!(self, Self::XRechnungXml | Self::ZugferdXRechnung)
    }

    pub fn bt24_guideline_id(self) -> &'static str {
        match self {
            Self::ZugferdEn16931 => BT24_ZUGFERD_EN16931,
            Self::XRechnungXml | Self::ZugferdXRechnung => BT24_XRECHNUNG_30,
        }
    }

    pub fn bt23_business_process_id(self) -> Option<&'static str> {
        match self {
            Self::ZugferdEn16931 => None,
            Self::XRechnungXml | Self::ZugferdXRechnung => Some(BT23_PEPPOL_BILLING),
        }
    }

    pub fn embedded_xml_filename(self) -> Option<&'static str> {
        match self {
            Self::ZugferdEn16931 => Some("factur-x.xml"),
            Self::XRechnungXml => None,
            Self::ZugferdXRechnung => Some("xrechnung.xml"),
        }
    }

    pub fn xmp_conformance_level(self) -> Option<&'static str> {
        match self {
            Self::ZugferdEn16931 => Some("EN 16931"),
            Self::XRechnungXml => None,
            Self::ZugferdXRechnung => Some("XRECHNUNG"),
        }
    }
}

impl fmt::Display for OutputMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// EN 16931 VAT classification (**TaxCategory**).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TaxCategory {
    /// `S` — Standard rated VAT (e.g. 19% or 7%).
    Standard,
    /// `E` — Exempt from VAT (e.g. §19 UStG Kleinunternehmer).
    ExemptKleinunternehmer,
    /// `AE` — VAT Reverse Charge (§13b UStG / EU B2B).
    ReverseCharge,
    /// `K` — VAT exempt for EEA intra-community supply of goods/services.
    IntraCommunity,
    /// `G` — Free export item, tax not charged (non-EU export).
    ExportNonEu,
    /// `Z` — Zero rated goods (e.g. §12 Abs. 3 UStG photovoltaic).
    ZeroRated,
}

impl TaxCategory {
    pub fn code(self) -> &'static str {
        match self {
            Self::Standard => "S",
            Self::ExemptKleinunternehmer => "E",
            Self::ReverseCharge => "AE",
            Self::IntraCommunity => "K",
            Self::ExportNonEu => "G",
            Self::ZeroRated => "Z",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw.trim().to_uppercase().as_str() {
            "S" => Ok(Self::Standard),
            "E" => Ok(Self::ExemptKleinunternehmer),
            "AE" => Ok(Self::ReverseCharge),
            "K" => Ok(Self::IntraCommunity),
            "G" => Ok(Self::ExportNonEu),
            "Z" => Ok(Self::ZeroRated),
            other => Err(CoreError::InvalidCode {
                kind: "TaxCategory",
                value: other.to_string(),
            }),
        }
    }

    pub fn requires_zero_rate(self) -> bool {
        !matches!(self, Self::Standard)
    }

    /// Default `BT-120` exemption reason text when the category requires one.
    pub fn default_exemption_reason(self) -> Option<&'static str> {
        match self {
            Self::Standard | Self::ZeroRated => None,
            Self::ExemptKleinunternehmer => Some(KLEINUNTERNEHMER_EXEMPTION_TEXT),
            Self::ReverseCharge => Some("Steuerschuldnerschaft des Leistungsempfängers"),
            Self::IntraCommunity => Some("Innergemeinschaftliche Lieferung"),
            Self::ExportNonEu => Some("Steuerfreie Ausfuhrlieferung"),
        }
    }

    /// Default `BT-121` CEF VATEX exemption reason code.
    /// Note: For §19 UStG (`E`), omit `BT-121` (no German Kleinunternehmer VATEX code exists; `BR-E-10` accepts `BT-120` alone).
    pub fn default_exemption_reason_code(self) -> Option<&'static str> {
        match self {
            Self::Standard | Self::ExemptKleinunternehmer | Self::ZeroRated => None,
            Self::ReverseCharge => Some("VATEX-EU-AE"),
            Self::IntraCommunity => Some("VATEX-EU-IC"),
            Self::ExportNonEu => Some("VATEX-EU-G"),
        }
    }
}

impl fmt::Display for TaxCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AllowanceChargeKind {
    /// Discount / allowance (`ChargeIndicator = false`).
    Allowance,
    /// Surcharge / charge (`ChargeIndicator = true`).
    Charge,
}

impl AllowanceChargeKind {
    pub fn is_charge(self) -> bool {
        matches!(self, Self::Charge)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allowance => "allowance",
            Self::Charge => "charge",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "allowance" => Ok(Self::Allowance),
            "charge" => Ok(Self::Charge),
            other => Err(CoreError::InvalidCode {
                kind: "AllowanceChargeKind",
                value: other.to_string(),
            }),
        }
    }
}

/// Line-level (`BG-27`/`BG-28`) or document-level (`BG-20`/`BG-21`) allowance/charge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowanceCharge {
    pub kind: AllowanceChargeKind,
    /// Optional calculation percentage (`BT-94`/`BT-101`/`BT-138`/`BT-143`).
    pub calculation_percent: Option<Decimal>,
    /// Optional base amount (`BT-93`/`BT-100`/`BT-137`/`BT-142`).
    pub basis_amount: Option<Decimal>,
    /// Positive actual amount in EUR (`BT-92`/`BT-99`/`BT-136`/`BT-141`).
    pub actual_amount: Decimal,
    /// Optional UNTDID 5189 (allowance) or UNTDID 7161 (charge) reason code.
    pub reason_code: Option<String>,
    /// Optional free-text reason (at least one of `reason` or `reason_code` required by EN 16931).
    pub reason: Option<String>,
    /// Document-level only (`BG-20`/`BG-21`): VAT category this allowance/charge applies to.
    pub tax_category: Option<TaxCategory>,
    /// Document-level only (`BG-20`/`BG-21`): VAT rate percent.
    pub vat_rate: Option<Decimal>,
}

/// XRechnung `BR-DE-18` structured Skonto payment discount term.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkontoTerm {
    pub days: u16,
    pub percent: Decimal,
    pub basis_amount: Option<Decimal>,
}

impl SkontoTerm {
    /// Format according to XRechnung `BR-DE-18`:
    /// `#SKONTO#TAGE=n#PROZENT=n.nn#` or `#SKONTO#TAGE=n#PROZENT=n.nn#BASISBETRAG=n.nn#`
    /// (uppercase, no extra whitespace, newline-terminated).
    pub fn format_br_de_18(&self) -> String {
        let pct = format!("{:.2}", round_money(self.percent));
        match self.basis_amount {
            Some(basis) => format!(
                "#SKONTO#TAGE={}#PROZENT={}#BASISBETRAG={}#\n",
                self.days,
                pct,
                format_amount_2dp(basis)
            ),
            None => format!("#SKONTO#TAGE={}#PROZENT={}#\n", self.days, pct),
        }
    }

    /// Format a human-readable summary alongside the `BR-DE-18` line.
    pub fn format_percent_display(&self) -> String {
        format_rate(self.percent)
    }
}

/// Free-text invoice note (`BG-1`: `BT-22`, optional `BT-21`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceNote {
    pub content: String,
    pub subject_code: Option<String>,
}

/// Single billed position (**LineItem**) on an **Invoice**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineItem {
    pub id: i64,
    pub sort_order: i32,
    /// Unique line identifier (`BT-126`, e.g. "1", "2").
    pub line_id: String,
    /// Item name (`BT-153`, mandatory).
    pub name: String,
    /// Optional detailed item description (`BT-154`).
    pub description: Option<String>,
    /// Billed quantity (`BT-129`).
    pub quantity: Decimal,
    /// UN/ECE Rec. 20 unit code (`BT-130`, e.g. "HUR", "DAY", "C62", "H87", "MON").
    pub unit_code: String,
    /// Item net price (`BT-146`).
    pub net_unit_price: Decimal,
    /// Price base quantity (`BT-149`, defaults to 1).
    pub base_quantity: Decimal,
    /// EN 16931 VAT category (`BT-151`).
    pub tax_category: TaxCategory,
    /// VAT rate percent (`BT-152`, e.g. 19, 7, 0).
    pub vat_rate: Decimal,
    /// Optional line-level allowances and charges (`BG-27`/`BG-28`).
    pub allowances_charges: Vec<AllowanceCharge>,
    /// Optional per-line service period start (`BT-134`).
    pub service_period_start: Option<Date>,
    /// Optional per-line service period end (`BT-135`).
    pub service_period_end: Option<Date>,
}

/// Default line item inside an **InvoiceTemplate**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateLineItem {
    pub id: i64,
    pub sort_order: i32,
    pub name_template: String,
    pub description_template: Option<String>,
    pub quantity: Decimal,
    pub unit_code: String,
    pub net_unit_price: Decimal,
    pub base_quantity: Decimal,
    pub tax_category: TaxCategory,
    pub vat_rate: Decimal,
}

/// Reusable invoice blueprint (**InvoiceTemplate**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceTemplate {
    pub id: i64,
    pub name: String,
    pub seller_id: i64,
    pub bank_account_id: i64,
    pub client_id: i64,
    pub layout_preset_id: i64,
    pub output_mode: OutputMode,
    pub prefix: String,
    pub payment_term_days: u16,
    pub payment_term_text: Option<String>,
    pub skonto: Option<SkontoTerm>,
    pub buyer_reference: Option<String>,
    pub lines: Vec<TemplateLineItem>,
}

/// Invoice lifecycle status (`Draft` -> `Finalized`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvoiceStatus {
    Draft,
    Finalized,
}

impl InvoiceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Finalized => "finalized",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "draft" => Ok(Self::Draft),
            "finalized" => Ok(Self::Finalized),
            other => Err(CoreError::InvalidCode {
                kind: "InvoiceStatus",
                value: other.to_string(),
            }),
        }
    }
}

/// Standard Invoice (UNTDID 1001 code `380`, EUR) moving from `Draft` to `Finalized` (**Invoice**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invoice {
    pub id: i64,
    pub seller_id: i64,
    pub bank_account_id: i64,
    pub client_id: i64,
    pub layout_preset_id: i64,
    pub output_mode: OutputMode,
    pub status: InvoiceStatus,
    /// Numbering prefix (used upon finalization if `invoice_number` is not yet assigned).
    pub prefix: String,
    /// Assigned upon finalization (or set on draft before finalization).
    pub invoice_number: Option<String>,
    /// Always `"380"` in v1.
    pub type_code: String,
    /// Always `"EUR"` in v1.
    pub currency_code: String,
    pub issue_date: Date,
    pub due_date: Date,
    pub service_period_start: Option<Date>,
    pub service_period_end: Option<Date>,
    /// Buyer reference / Leitweg-ID (`BT-10`).
    pub buyer_reference: Option<String>,
    /// Purchase Order reference (`BT-13`).
    pub buyer_order_reference: Option<String>,
    /// Contract reference (`BT-12`).
    pub contract_reference: Option<String>,
    pub payment_term_days: u16,
    pub payment_term_text: Option<String>,
    pub skonto: Option<SkontoTerm>,
    /// Total prepaid amount (`BT-113`) in minor units (euro cents), default 0.
    pub prepaid_minor: i64,
    pub notes: Vec<InvoiceNote>,
    pub line_items: Vec<LineItem>,
    pub document_allowances_charges: Vec<AllowanceCharge>,
    /// Exact 64-bit minor units (euro cents) totals stored in SQLite `INTEGER` columns.
    pub net_minor: i64,
    pub vat_minor: i64,
    pub gross_minor: i64,
    pub due_payable_minor: i64,
    pub output_path: Option<String>,
    pub sha256: Option<String>,
    pub template_version: String,
    pub created_at: String,
    pub finalized_at: Option<String>,
}

/// Frozen, immutable copy of inputs captured when an **Invoice** is finalized (**InvoiceSnapshot**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceSnapshot {
    pub invoice_id: i64,
    pub seller: SellerProfile,
    pub bank_account: BankAccount,
    pub client: Client,
    pub layout_preset: LayoutPreset,
    pub line_items: Vec<LineItem>,
    pub document_allowances_charges: Vec<AllowanceCharge>,
    pub notes: Vec<InvoiceNote>,
    pub skonto: Option<SkontoTerm>,
    pub template_version: String,
    pub captured_at: String,
}

/// Atomic, strictly monotonic counter scoped to `(seller_id, prefix, year)` (**InvoiceSequence**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvoiceSequence {
    pub seller_id: i64,
    pub prefix: String,
    pub year: i32,
    pub last_number: i64,
}

/// Format an invoice number as `{prefix}-{year:04}-{counter:03}` (matching `src/ConfigState.ps1`).
pub fn format_invoice_number(prefix: &str, year: i32, counter: i64) -> String {
    format!("{}-{:04}-{:03}", prefix.trim(), year, counter)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchScheduleKind {
    Monthly,
    Quarterly,
    Manual,
}

impl BatchScheduleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Monthly => "monthly",
            Self::Quarterly => "quarterly",
            Self::Manual => "manual",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "monthly" => Ok(Self::Monthly),
            "quarterly" => Ok(Self::Quarterly),
            "manual" => Ok(Self::Manual),
            other => Err(CoreError::InvalidCode {
                kind: "BatchScheduleKind",
                value: other.to_string(),
            }),
        }
    }
}

/// Stored recurring or manual billing definition (**BatchJob**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchJob {
    pub id: i64,
    pub name: String,
    pub template_id: i64,
    pub enabled: bool,
    pub schedule_kind: BatchScheduleKind,
    pub schedule_expr: Option<String>,
    pub default_quantity: Option<Decimal>,
    pub output_dir_override: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchRunStatus {
    Running,
    Succeeded,
    Failed,
    Skipped,
}

impl BatchRunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub fn parse(raw: &str) -> CoreResult<Self> {
        match raw {
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "skipped" => Ok(Self::Skipped),
            other => Err(CoreError::InvalidCode {
                kind: "BatchRunStatus",
                value: other.to_string(),
            }),
        }
    }
}

/// Recorded execution of a **BatchJob** for a specific `period_key` (**BatchRun**).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRun {
    pub id: i64,
    pub batch_job_id: i64,
    pub period_key: String,
    pub invoice_id: Option<i64>,
    pub status: BatchRunStatus,
    pub error_message: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}
