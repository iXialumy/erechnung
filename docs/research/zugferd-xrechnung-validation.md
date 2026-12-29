# Research: ZUGFeRD 2.3 (EN 16931) & XRechnung 3.0 (B2G) Schema, Rules, Rust Crates, and CI Validation

- **Ticket**: [iXialumy/erechnung#14](https://github.com/iXialumy/erechnung/issues/14)
- **Parent Map**: [iXialumy/erechnung#10](https://github.com/iXialumy/erechnung/issues/10)
- **Baseline inspected**: `src/ZugferdXml.ps1`, `src/PdfA3Writer.ps1`, `.github/workflows/ci.yml` on `main`
- **Date**: 2026-12-29

---

## Executive Recommendation

1. **Single XML syntax (UN/CEFACT CII D16B) for both standards**: Emit **CII D16B** (`rsm:CrossIndustryInvoice`) for both ZUGFeRD 2.3 (Factur-X 1.07 EN 16931) and XRechnung 3.0 (B2G). ZUGFeRD 2.3 mandates CII exclusively, while XRechnung 3.0 normatively supports both CII and UBL (validated identically by KoSIT). One CII serializer avoids dual-syntax drift between PDF-embedded and standalone XML.
2. **Three v1 output modes from one domain model**:
   - **ZUGFeRD 2.3 EN 16931 PDF/A-3b** (`factur-x.xml`, `fx:ConformanceLevel=EN 16931`, `BT-24=urn:cen.eu:en16931:2017`) — B2B default.
   - **Standalone XRechnung 3.0 CII XML** (`*.xml`, `BT-24=urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0`) — German B2G portal submission (ZRE / OZG-RE).
   - **ZUGFeRD 2.3 XRechnung PDF/A-3b** (`xrechnung.xml`, `fx:ConformanceLevel=XRECHNUNG`, XRechnung 3.0 `BT-24`) — optional hybrid B2G / archive mode.
3. **Rust crate stack** (industry-standard, actively maintained):
   - **`quick-xml` 0.43.0** (streaming `Writer` API, not serde derives) for strict CII D16B `xsd:sequence` order and automatic XML escaping.
   - **`rust_decimal` 1.43.0** with `RoundingStrategy::MidpointAwayFromZero` for exact EUR financial arithmetic.
   - **`jiff` 0.2.37** (or `time` 0.3.55) for calendar dates (`format="102"` / `YYYYMMDD`). **Do NOT use `chrono`**: `chrono` 0.4.46 is officially deprecated and unmaintained (`RUSTSEC-2026-0543`).
4. **CI validation gate (GitHub Actions, Java 17)**: Validate a multi-scenario fixture matrix with **veraPDF 1.30.4** (PDF/A-3b), **Mustangproject CLI 2.27.0** (ZUGFeRD 2.3 / EN 16931 + arithmetic + XMP), and **KoSIT Validator 1.6.3** with **XRechnung Validator Configuration `v2026-08-31`** (XRechnung 3.0.2 / CEN Schematron 1.3.16 / XRechnung Schematron 2.6.0).

---

## 1. Schema Delta: Current Baseline (`src/ZugferdXml.ps1`) → Multi-Line, Multi-VAT, §19 UStG, Allowances/Charges & References

### 1.1 Current Baseline (`src/ZugferdXml.ps1`)

The existing PowerShell prototype generates a minimal single-line CII D16B document with:
- Fixed `BT-24` = `urn:cen.eu:en16931:2017`, `BT-3` = `380`, `BT-5` = `EUR`, `BT-81` = `58` (SEPA credit transfer).
- One hardcoded `ram:IncludedSupplyChainTradeLineItem` (`LineID = 1`, `unitCode = HUR`, `CategoryCode = S`).
- One `ram:ApplicableTradeTax` (`BG-23`, hardcoded `CategoryCode = S`).
- Seller tax registration hardcoded to `schemeID="VA"` (VAT ID only; no `FC` Steuernummer fallback).
- Missing: `BuyerReference` (`BT-10`), `BuyerOrderReferencedDocument` (`BT-13`), `DefinedTradeContact` (`BG-6`), electronic addresses (`BT-34`, `BT-49`), invoice notes (`BG-1`), line/header allowances and charges (`BG-20`, `BG-21`, `BG-27`, `BG-28`), tax exemption reason/code (`BT-120`, `BT-121`), and multi-rate `BG-23` aggregation.

### 1.2 Required CII D16B Schema Delta

CII D16B content models are strict `xsd:sequence` definitions ([CEN uncoupled D16B subset schema order table](https://docs.rs/en16931-formats/latest/src/en16931_formats/cii/order.rs.html)); emitting elements out of order fails XSD validation even when Schematron passes.

| Feature | EN 16931 Term(s) | CII D16B Path & Exact Child Order | Notes / Rules |
|---|---|---|---|
| **Invoice notes** (optional, e.g. §19 UStG / legal text) | `BG-1`, `BT-22`, `BT-21` | `rsm:ExchangedDocument/ram:IncludedNote` → `ram:Content`, optional `ram:SubjectCode` | Placed after `ram:IssueDateTime` inside `rsm:ExchangedDocument`. |
| **Multi-line items** | `BG-25`, `BT-126`..`BT-155` | Repeat `ram:IncludedSupplyChainTradeLineItem` (1..n) inside `rsm:SupplyChainTradeTransaction` **before** `ram:ApplicableHeaderTradeAgreement` | `LineID` (`BT-126`) unique per invoice; `BilledQuantity/@unitCode` (`BT-130`) configurable UN/ECE Rec. 20 code (e.g. `HUR`, `DAY`, `C62`, `H87`, `MON`, `XPK`). |
| **Line-level description** (optional) | `BT-154` | `ram:SpecifiedTradeProduct` → `ram:Name`, optional `ram:Description` | `Name` (`BT-153`) mandatory; `Description` (`BT-154`) follows `Name`. |
| **Line-level allowances / charges** (optional) | `BG-27`, `BG-28` (`BT-136`..`BT-145`) | Inside `ram:SpecifiedLineTradeSettlement`: `ram:ApplicableTradeTax` → optional `ram:BillingSpecifiedPeriod` → `0..n` `ram:SpecifiedTradeAllowanceCharge` → `ram:SpecifiedTradeSettlementLineMonetarySummation` | `ChargeIndicator/udt:Indicator` = `false` (allowance / discount) or `true` (charge). See child order below. |
| **Buyer reference / Leitweg-ID** | `BT-10` | `ram:ApplicableHeaderTradeAgreement/ram:BuyerReference` | **First** child (before `SellerTradeParty`). Optional in ZUGFeRD EN 16931, **mandatory** in XRechnung 3.0 (`BR-DE-15`). |
| **Seller contact** | `BG-6` (`BT-41`, `BT-42`, `BT-43`) | `ram:SellerTradeParty/ram:DefinedTradeContact` → `ram:PersonName`, `ram:TelephoneUniversalCommunication/ram:CompleteNumber`, `ram:EmailURIUniversalCommunication/ram:URIID` | Placed **after** `ram:Name` and **before** `ram:PostalTradeAddress`. Mandatory in XRechnung 3.0 (`BR-DE-2`, `BR-DE-5..7`). |
| **Seller & Buyer electronic addresses** | `BT-34`, `BT-49` | `ram:SellerTradeParty/ram:URIUniversalCommunication/ram:URIID[@schemeID]` and `ram:BuyerTradeParty/ram:URIUniversalCommunication/ram:URIID[@schemeID]` | Placed **after** `ram:PostalTradeAddress` and **before** `ram:SpecifiedTaxRegistration`. `@schemeID` from CEF EAS code list (e.g. `EM` for email, `0204` for German Leitweg-ID). Mandatory in XRechnung 3.0 (`PEPPOL-EN16931-R020` / `R010`). |
| **Seller tax number (Steuernummer) & VAT ID** | `BT-31`, `BT-32` | `ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID[@schemeID]` (`VA` = USt-IdNr., `FC` = Steuernummer) | Repeat `SpecifiedTaxRegistration` if both are present. For §19 UStG Kleinunternehmer without USt-IdNr., emit `schemeID="FC"` (`BR-E-02` / `BR-DE-16`). |
| **Buyer VAT ID** (optional) | `BT-48` | `ram:BuyerTradeParty/ram:SpecifiedTaxRegistration/ram:ID[@schemeID="VA"]` | Required for EU reverse-charge (`AE`) or intra-community supply (`K`). |
| **Purchase Order / Contract reference** (optional) | `BT-13`, `BT-12` | Inside `ram:ApplicableHeaderTradeAgreement` **after** `ram:BuyerTradeParty`: `ram:BuyerOrderReferencedDocument/ram:IssuerAssignedID` (`BT-13`), `ram:ContractReferencedDocument/ram:IssuerAssignedID` (`BT-12`) | Strict order: `BuyerTradeParty` → `BuyerOrderReferencedDocument` → `ContractReferencedDocument`. |
| **Multi-VAT breakdown** | `BG-23` (`BT-116`..`BT-121`) | Repeat `ram:ApplicableTradeTax` (1..n) inside `ram:ApplicableHeaderTradeSettlement`, one per distinct `(CategoryCode, RateApplicablePercent)` pair | Strict child order: `CalculatedAmount` → `TypeCode` → `ExemptionReason` → `BasisAmount` → `CategoryCode` → `ExemptionReasonCode` → `RateApplicablePercent`. |
| **Document-level allowances / charges** (optional) | `BG-20`, `BG-21` (`BT-92`..`BT-105`) | `0..n` `ram:SpecifiedTradeAllowanceCharge` inside `ram:ApplicableHeaderTradeSettlement`, **after** `ram:BillingSpecifiedPeriod` and **before** `ram:SpecifiedTradePaymentTerms` | Must include `ram:CategoryTradeTax` (`TypeCode="VAT"`, `CategoryCode`, `RateApplicablePercent`) so it rolls into `BG-23`. |
| **Header monetary summation** | `BG-22` (`BT-106`..`BT-115`) | `ram:SpecifiedTradeSettlementHeaderMonetarySummation` → `LineTotalAmount` (`BT-106`) → optional `ChargeTotalAmount` (`BT-108`) → optional `AllowanceTotalAmount` (`BT-107`) → `TaxBasisTotalAmount` (`BT-109`) → `TaxTotalAmount[@currencyID]` (`BT-110`) → `GrandTotalAmount` (`BT-112`) → optional `TotalPrepaidAmount` (`BT-113`) → `DuePayableAmount` (`BT-115`) | Note XSD order: `ChargeTotalAmount` comes **before** `AllowanceTotalAmount` (opposite of BT numbering). |

### 1.3 Strict Child Order for `ram:SpecifiedTradeAllowanceCharge`

Both document-level (`BG-20`/`BG-21`) and line-level (`BG-27`/`BG-28`) use `TradeAllowanceChargeType` ([CEN D16B sequence](https://docs.rs/en16931-formats/latest/src/en16931_formats/cii/order.rs.html), [facturx CII reference](https://hex.pm/packages/facturx/0.7.0/files/lib/facturx/cii.ex)):
1. `ram:ChargeIndicator/udt:Indicator` (`false` = allowance/discount, `true` = charge)
2. `ram:CalculationPercent` (optional, `BT-94`/`BT-101`/`BT-138`/`BT-143`)
3. `ram:BasisAmount` (optional, `BT-93`/`BT-100`/`BT-137`/`BT-142`)
4. `ram:ActualAmount` (mandatory, 2 decimals, positive value)
5. `ram:ReasonCode` (optional, UNTDID 5189 for allowances / UNTDID 7161 for charges — **precedes** `Reason`!)
6. `ram:Reason` (optional, free text; at least one of `Reason` or `ReasonCode` required by `BR-33`/`BR-38`/`BR-42`/`BR-44`)
7. `ram:CategoryTradeTax` (document-level `BG-20`/`BG-21` **only**, not line-level): `ram:TypeCode` (`VAT`) → `ram:CategoryCode` → `ram:RateApplicablePercent`

### 1.4 §19 UStG Kleinunternehmer & VAT Exemption Rules

Verified against CEN EN 16931 Schematron 1.3.16 (`BR-CL-22`, `BR-E-*`) and KoSIT Validator `v2026-08-31` ([CTC Engine Schematron guide](https://ctc-engine.com/de/anleitungen/schematron-e-rechnung), [Annehmbar Kleinunternehmer XRechnung example validated with KoSIT v2026-08-31](https://www.annehmbar.com/xrechnung-beispiel/kleinunternehmer)):

| Scenario | `CategoryCode` (`BT-151` / `BT-118`) | `RateApplicablePercent` (`BT-152` / `BT-119`) | `ExemptionReason` (`BT-120`) | `ExemptionReasonCode` (`BT-121`) | Seller Tax ID (`BT-31`/`BT-32`) |
|---|---|---|---|---|---|
| **Standard VAT (19% / 7%)** | `S` | `19` or `7` | omit | omit | `VA` (USt-IdNr.) or `FC` (Steuernummer) |
| **§19 UStG Kleinunternehmer** | **`E`** (Exempt from VAT) | **`0`** (required by `BR-E-05` & `BR-DE-14`) | `"Gemäß § 19 UStG wird keine Umsatzsteuer berechnet."` | **omit** (no German Kleinunternehmer code exists in CEF VATEX; `BR-E-10` accepts `BT-120` alone) | `FC` (Steuernummer) or `VA` (required by `BR-E-02` & `BR-DE-16`) |
| **Reverse Charge (§13b UStG / EU B2B)** | `AE` | `0` | e.g. `"Steuerschuldnerschaft des Leistungsempfängers"` | `VATEX-EU-AE` | `VA` (both seller & buyer `BT-48` required by `BR-AE-02`) |
| **Intra-community supply** | `K` | `0` | e.g. `"Innergemeinschaftliche Lieferung"` | `VATEX-EU-IC` | `VA` (both seller & buyer `BT-48` required) |
| **Export outside EU** | `G` | `0` | e.g. `"Steuerfreie Ausfuhrlieferung"` | `VATEX-EU-G` | `VA` or `FC` |
| **Zero-rated (e.g. §12 Abs. 3 UStG PV)** | `Z` | `0` | omit | omit | `VA` or `FC` |

**Important**: In `ram:ApplicableTradeTax` (`BG-23`), `ram:ExemptionReason` (`BT-120`) MUST appear **after `TypeCode` and before `BasisAmount`**, whereas `ram:ExemptionReasonCode` (`BT-121`) MUST appear **after `CategoryCode` and before `RateApplicablePercent`** ([CEN D16B `ApplicableTradeTax` sequence](https://docs.rs/en16931-formats/latest/src/en16931_formats/cii/order.rs.html)).

### 1.5 EN 16931 Arithmetic & Rounding Invariants (`BR-CO-10`..`BR-CO-17`)

Mustangproject runs an arithmetic recalculation check by default (`--action validate`, disabled only via `--no-arithmetic-check`). Compute all monetary totals in `rust_decimal::Decimal` using `RoundingStrategy::MidpointAwayFromZero` to 2 decimal places:
1. **Line net amount (`BT-131`)**: `round2(qty * (net_price / base_qty) + sum(line_charges) - sum(line_allowances))`.
2. **Sum of line net amounts (`BT-106`)**: `sum(BT-131)` (`BR-CO-10`).
3. **Document allowance/charge totals (`BT-107`, `BT-108`)**: `sum(BG-20.ActualAmount)` and `sum(BG-21.ActualAmount)` (`BR-CO-11`, `BR-CO-12`).
4. **Per-VAT-bucket taxable basis (`BT-116`)**: for each distinct `(CategoryCode, Rate)`, `sum(matching line BT-131) + sum(matching BG-21) - sum(matching BG-20)`.
5. **Per-VAT-bucket tax amount (`BT-117`)**: `round2(BT-116 * rate / 100)` (`BR-CO-17`).
6. **Invoice totals (`BG-22`)**:
   - `BT-109` (`TaxBasisTotalAmount`) = `BT-106 - BT-107 + BT-108` = `sum(BT-116)` (`BR-CO-13`).
   - `BT-110` (`TaxTotalAmount`) = `sum(BT-117)` (`BR-CO-14`).
   - `BT-112` (`GrandTotalAmount`) = `BT-109 + BT-110` (`BR-CO-15`).
   - `BT-115` (`DuePayableAmount`) = `BT-112 - BT-113` (`TotalPrepaidAmount`, default `0.00`) (`BR-CO-16`).

---

## 2. Full XRechnung 3.0 (B2G) Requirements

Primary sources: [KoSIT XRechnung 3.0.2 English Summary](https://xeinkauf.de/app/uploads/2024/10/XRechnung-EnglishSummary-v302.pdf), [KoSIT `XRechnung-CII-validation.sch` (v2.6.0, 2026-08-31)](https://github.com/itplr-kosit/xrechnung-schematron/blob/master/src/validation/schematron/cii/XRechnung-CII-validation.sch), and [xrechnung-schematron CHANGELOG](https://github.com/itplr-kosit/xrechnung-schematron/blob/master/CHANGELOG.md).

### 2.1 Profile Identifiers (`BT-24` & `BT-23`)

- **`BT-24` (`GuidelineSpecifiedDocumentContextParameter/ID`)**:
  - ZUGFeRD 2.3 EN 16931: `urn:cen.eu:en16931:2017`
  - XRechnung 3.0 CIUS: `urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0` (enforced by `BR-DE-21`)
- **`BT-23` (`BusinessProcessSpecifiedDocumentContextParameter/ID`)**:
  - Optional in EN 16931, recommended for XRechnung 3.0 / Peppol compatibility: `urn:fdc:peppol.eu:2017:poacc:billing:01:1.0` (placed **before** `GuidelineSpecifiedDocumentContextParameter` inside `rsm:ExchangedDocumentContext`).

### 2.2 Mandatory XRechnung 3.0 Rules Beyond EN 16931 (`BR-DE-*`, `PEPPOL-*`, `BR-TMP-*`)

| Rule ID | Severity | Requirement | CII Mapping |
|---|---|---|---|
| **`PEPPOL-EN16931-R010`** | **Fatal** | Buyer electronic address (`BT-49`) MUST be provided. | `BuyerTradeParty/URIUniversalCommunication/URIID[@schemeID]` (e.g. `schemeID="EM"` for email or `schemeID="0204"` for Leitweg-ID). |
| **`PEPPOL-EN16931-R020`** | **Fatal** | Seller electronic address (`BT-34`) MUST be provided. | `SellerTradeParty/URIUniversalCommunication/URIID[@schemeID]` (e.g. `schemeID="EM"`). |
| **`BR-DE-1`** | **Fatal** | Payment instructions (`BG-16`) MUST be provided. | `ApplicableHeaderTradeSettlement/SpecifiedTradeSettlementPaymentMeans` |
| **`BR-DE-2`**, **`BR-DE-5`**, **`BR-DE-6`**, **`BR-DE-7`** | **Fatal** | Seller contact (`BG-6`) MUST be provided with name (`BT-41`), phone (`BT-42`), and email (`BT-43`). | `SellerTradeParty/DefinedTradeContact` (`PersonName`, `TelephoneUniversalCommunication/CompleteNumber`, `EmailURIUniversalCommunication/URIID`) |
| **`BR-DE-27`**, **`BR-DE-28`** | Warning | `BT-42` phone SHOULD contain ≥ 3 digits; `BT-43` email SHOULD have exactly one `@` flanked by ≥ 2 chars on each side, no spaces/leading/trailing dots. | Validate in Rust domain layer before export. |
| **`BR-DE-3`**, **`BR-DE-4`**, **`BR-DE-8`**, **`BR-DE-9`** | **Fatal** | City and postal code MUST be provided for both Seller (`BT-37`, `BT-38`) and Buyer (`BT-52`, `BT-53`). (`BR-DE-10`/`11` same for Deliver-to `BG-15` if present.) | `PostalTradeAddress/PostcodeCode` and `CityName` |
| **`BR-DE-14`** | **Fatal** | VAT category rate (`BT-119`) MUST be provided in `BG-23`. | `ApplicableTradeTax/RateApplicablePercent` (`0` for exempt `E`). |
| **`BR-DE-15`** | **Fatal** | Buyer reference (`BT-10`, typically **Leitweg-ID** in B2G) MUST be provided. | `ApplicableHeaderTradeAgreement/BuyerReference` |
| **`BR-DE-16`** | **Fatal** | When using VAT codes `S, Z, E, AE, K, G, L, M`, at least one of Seller VAT ID (`BT-31`), Seller tax number (`BT-32`), or Tax Representative (`BG-11`) MUST be provided. | `SellerTradeParty/SpecifiedTaxRegistration/ID[@schemeID="VA" or "FC"]` |
| **`BR-DE-17`** | Warning | `BT-3` Invoice type code restricted to UNTDID 1001: `326`, `380`, `384`, `389`, `381`, `875`, `876`, `877`. | `ExchangedDocument/TypeCode` (`380` standard, `381` credit note, `384` correction) |
| **`BR-DE-18`** | **Fatal** | If Skonto is specified in `BT-20`, it MUST follow `#SKONTO#TAGE=n#PROZENT=n.nn#` (optional `#BASISBETRAG=n.nn#`), uppercase, no extra whitespace, newline-terminated. | `SpecifiedTradePaymentTerms/Description` |
| **`BR-DE-19`**, **`BR-DE-23-a/b`** | Warning / **Fatal** | For credit transfer (`BT-81` = `30` or `58`), `BG-17` (`PayeePartyCreditorFinancialAccount/IBANID`) MUST be present, `BG-18`/`BG-19` MUST NOT be present, and `BT-84` SHOULD be a valid IBAN (`58`). (`BR-DE-24`/`25`/`30`/`31` cover card/direct-debit equivalents.) | `SpecifiedTradeSettlementPaymentMeans` |
| **`BR-DE-21`** | Warning | `BT-24` MUST syntactically match the XRechnung identifier. | `GuidelineSpecifiedDocumentContextParameter/ID` |
| **`BR-DE-22`**, **`BR-DE-26`** | **Fatal** / Warning | Attachment filenames (`BG-24`) unique (`BR-DE-22`); corrected invoice `BT-3=384` SHOULD reference preceding invoice `BG-3` (`BR-DE-26`). | `AdditionalReferencedDocument` / `InvoiceReferencedDocument` |
| **`BR-TMP-7`** | Warning (becoming Fatal) | All CII date elements (`BT-2`, `BT-7`, `BT-9`, `BT-26`, `BT-72`, `BT-73`, `BT-74`, `BT-134`, `BT-135`) MUST carry `format="102"` and `YYYYMMDD` value (added in XRechnung Schematron 2.6.0). | `udt:DateTimeString[@format="102"]` |
| **`BR-DE-TMP-32`** | Info | Invoice should include delivery/service date via `BT-72`, `BG-14` (`BillingSpecifiedPeriod`), or per-line `BG-26`. | `BillingSpecifiedPeriod` (already emitted in baseline). |

*Note on Peppol rules in CII*: Per the [XRechnung 3.0.2 English Summary](https://xeinkauf.de/app/uploads/2024/10/XRechnung-EnglishSummary-v302.pdf), `PEPPOL-EN16931-R010` (`BT-49`) and `PEPPOL-EN16931-R020` (`BT-34`) were temporarily warnings in CII in XRechnung 3.0.0 and raised to **fatal** in the 2024 bugfix release (XRechnung 3.0.2 / Schematron 2.x). Always require both in XRechnung mode.

### 2.3 CII vs. UBL Syntax Decision

| Criterion | UN/CEFACT CII D16B | UBL 2.1 |
|---|---|---|
| **ZUGFeRD 2.3 / Factur-X 1.07** | **Required** (only allowed XML syntax) | Not permitted in Factur-X/ZUGFeRD |
| **XRechnung 3.0 (KoSIT)** | **Fully supported** (normative syntax) | Fully supported (normative syntax) |
| **KoSIT Validator 1.6.3** | Validated via `EN16931 XRechnung (CII)` scenario | Validated via `EN16931 XRechnung (UBL)` scenario |
| **Engineering cost** | **One serializer** shared by all 3 export modes | Second XML serializer + second test matrix |

**Recommendation**: Standardize on **CII D16B** for v1. UBL can remain out of scope unless a future Peppol-access-point integration explicitly requires UBL.

### 2.4 Standalone XRechnung XML vs. ZUGFeRD 2.3 XRechnung PDF/A-3b Profile

Per the [ZUGFeRD 2.3.2 / Factur-X 1.07.2 Specification (§6.2–§6.3, `BR-HYBRID-*`)](https://github.com/phax/kaltblut/blob/main/docs/2.3.2.md):

| Property | ZUGFeRD 2.3 EN 16931 (PDF/A-3b) | Standalone XRechnung 3.0 (XML) | ZUGFeRD 2.3 XRechnung (PDF/A-3b) |
|---|---|---|---|
| **Primary use case** | German/EU B2B | German B2G portals (ZRE, OZG-RE, federal/state) | Hybrid B2G + human-readable archive |
| **Output file** | `*.pdf` (PDF/A-3b + embedded XML) | `*.xml` (UTF-8, no BOM) | `*.pdf` (PDF/A-3b + embedded XML) |
| **Embedded XML filename (`/F`, `/UF`, `/Names`)** | `factur-x.xml` | n/a | `xrechnung.xml` (`BR-HYBRID-13`/`14`) |
| **`/AFRelationship`** | `/Alternative` (Germany §6.2.2) | n/a | `/Alternative` (Germany §6.2.2) |
| **XMP namespace URI** | `urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#` | n/a | `urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#` |
| **XMP `fx:DocumentType`** | `INVOICE` | n/a | `INVOICE` |
| **XMP `fx:DocumentFileName`** | `factur-x.xml` | n/a | `xrechnung.xml` |
| **XMP `fx:ConformanceLevel`** | `EN 16931` | n/a | `XRECHNUNG` |
| **XMP `fx:Version`** | `1.0` | n/a | `1.0` (`BR-HYBRID-10` — note: some FeRD 2.3.2 samples showed `3.0`, see [horstoeko/zugferd#286](https://github.com/horstoeko/zugferd/issues/286); verify against Mustangproject CLI in CI) |
| **XML `BT-24`** | `urn:cen.eu:en16931:2017` | `urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0` | `urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0` |

**Note on German B2G portals**: ZRE / OZG-RE portals accept standalone XRechnung XML directly and often reject hybrid PDFs. Supporting **standalone `.xml` export** alongside ZUGFeRD PDF/A-3b is therefore essential for real B2G compliance.

---

## 3. Industry-Standard Rust Crates

All crate versions, licenses, MSRVs, and maintenance statuses were verified directly on `crates.io` on 2026-12-29.

| Concern | Recommended Crate | Version | License | MSRV | Downloads (Total) | Rationale |
|---|---|---|---|---|---|---|
| **XML generation & escaping** | [`quick-xml`](https://crates.io/crates/quick_xml) | `0.43.0` | MIT | 1.86 | 661M+ | De facto standard Rust XML crate. Use `quick_xml::Writer` (streaming event API with `BytesStart`/`BytesText`/`BytesEnd` + `write_event`) for explicit control over CII D16B `xsd:sequence` order, namespace prefixes (`rsm:`, `ram:`, `udt:`, `qdt:`), and automatic attribute/text escaping. Avoid `serde` XML serialization for CII due to strict element ordering and conditional attributes. |
| **Exact decimal money arithmetic** | [`rust_decimal`](https://crates.io/crates/rust_decimal) | `1.43.0` | MIT | 1.67.1 | 204M+ | 96-bit integer + scale + sign pure-Rust decimal with zero floating-point drift. Supports `RoundingStrategy::MidpointAwayFromZero` (German commercial rounding), `.round_dp_with_strategy(2, ...)`, `format!("{:.2}", val)` for amounts, and `.normalize()` for quantities/rates. |
| **Calendar dates (`BT-2`, `BT-9`, `BG-14`)** | [`jiff`](https://crates.io/crates/jiff) *(primary)* or [`time`](https://crates.io/crates/time) *(alternative)* | `0.2.37` (`jiff`) / `0.3.55` (`time`) | Unlicense OR MIT (`jiff`) / MIT OR Apache-2.0 (`time`) | 1.70 (`jiff`) / 1.88 (`time`) | 203M+ (`jiff`) / 1.25B+ (`time`) | **`chrono` 0.4.46 is DEPRECATED and unmaintained (`RUSTSEC-2026-0543`)**; its own [crates.io README](https://crates.io/crates/chrono) recommends migrating to `jiff` or `time`. `jiff::civil::Date` gives clean timezone-free calendar dates, month-end/billing-period arithmetic, `strftime("%Y%m%d")` for CII `format="102"`, and low MSRV (1.70). |

### In-Process Validation vs. External CI Validators

There is no production-grade, industry-standard pure-Rust XSD 1.0 + ISO Schematron (XSLT 2.0/3.0) validator. Follow a **two-layer validation architecture**:
1. **In-process Rust domain validator** (in the shared `core` crate, runs before export and in `cargo test`): enforces required fields per profile (`ZugferdEn16931` vs `XRechnung30`), `BR-DE-1..31` / `PEPPOL-EN16931-R010/R020`, IBAN mod-97 checksum (`BR-DE-19`), `BT-42`/`BT-43` format (`BR-DE-27`/`28`), VAT category/exemption invariants (`BR-E-*`, `BR-AE-*`, `BR-DE-16`), and `BR-CO-10..17` arithmetic invariants.
2. **External authoritative validators in CI**: veraPDF + Mustangproject CLI + KoSIT Validator run on generated fixtures on every PR and push to `main`.

---

## 4. Concrete GitHub Actions CI Validation Setup

### 4.1 Pinned Tool Versions (Verified 2026-12-29)

Upgrade the existing `.github/workflows/ci.yml` (which currently pins older `veraPDF 1.26.5` and `Mustang-CLI 2.16.2` and lacks KoSIT) to:

| Tool | Version | Official Download URL | Validates |
|---|---|---|---|
| **Java (Temurin)** | `17` | `actions/setup-java@v4` (`distribution: temurin`) | Runtime for all 3 validators (KoSIT 1.6.x requires Java 11+). |
| **veraPDF CLI** | `1.30.4` | `https://software.verapdf.org/releases/1.30/verapdf-greenfield-1.30.4-installer.zip` | PDF/A-3b conformance (`--flavour 3b --format text`). |
| **Mustangproject CLI** | `2.27.0` | `https://github.com/ZUGFeRD/mustangproject/releases/download/core-2.27.0/Mustang-CLI-2.27.0.jar` | ZUGFeRD 2.3 / Factur-X 1.07 PDF+XMP+CII XSD+EN 16931 Schematron+arithmetic (`--action validate --no-notices --disable-file-logging --fail-on-warnings --source <file>`). |
| **KoSIT Validator** | `1.6.3` | `https://repo1.maven.org/maven2/org/kosit/validator/1.6.3/validator-1.6.3-standalone.jar` | Official German federal XRechnung validator engine ([CLI docs](https://github.com/itplr-kosit/validator/blob/main/docs/cli.md)). |
| **KoSIT XRechnung Config** | `v2026-08-31` (XRechnung 3.0.2) | `https://github.com/itplr-kosit/validator-configuration-xrechnung/releases/download/v2026-08-31/xrechnung-3.0.2-validator-configuration-2026-08-31.zip` | Bundles CEN Schematron 1.3.16 + XRechnung Schematron 2.6.0 ([releases](https://github.com/itplr-kosit/validator-configuration-xrechnung/releases)). |

**KoSIT Validator exit codes** ([`docs/cli.md`](https://github.com/itplr-kosit/validator/blob/main/docs/cli.md)):
- `0` = all validated XML files are acceptable.
- `> 0` = number of rejected XML files (fails CI step automatically).
- `-1` / `-2` = CLI argument or configuration error.

### 4.2 Recommended Fixture Matrix to Generate in CI

Have the Rust CLI (or an integration test binary) emit these fixtures into `ci-artifacts/`:
1. `zugferd-single-19.pdf` — ZUGFeRD 2.3 EN 16931, single line, 19% VAT (`S`).
2. `zugferd-multiline-mixed-vat.pdf` — ZUGFeRD 2.3 EN 16931, multi-line, mixed 19% + 7% (`S`), header discount (`BG-20`) + line discount (`BG-27`) + PO ref (`BT-13`).
3. `zugferd-kleinunternehmer.pdf` — ZUGFeRD 2.3 EN 16931, §19 UStG (`CategoryCode=E`, `Rate=0`, `BT-120`, Steuernummer `FC`).
4. `xrechnung-standard.xml` — Standalone XRechnung 3.0 CII XML, multi-line, Leitweg-ID (`BT-10`), `BG-6`, `BT-34`/`BT-49`.
5. `xrechnung-kleinunternehmer.xml` — Standalone XRechnung 3.0 CII XML, §19 UStG (`E`, `0`, `FC`).
6. `zugferd-xrechnung-hybrid.pdf` — ZUGFeRD 2.3 XRechnung PDF/A-3b (`xrechnung.xml`, `fx:ConformanceLevel=XRECHNUNG`).

### 4.3 GitHub Actions Job Blueprint

```yaml
  validate-einvoices:
    name: Validate PDF/A-3b (veraPDF), ZUGFeRD 2.3 (Mustangproject), XRechnung 3.0 (KoSIT)
    needs: rust-fixtures
    runs-on: ubuntu-latest
    env:
      VERAPDF_VERSION: "1.30.4"
      MUSTANG_VERSION: "2.27.0"
      KOSIT_VALIDATOR_VERSION: "1.6.3"
      KOSIT_CONFIG_TAG: "v2026-08-31"
      KOSIT_CONFIG_ZIP: "xrechnung-3.0.2-validator-configuration-2026-08-31.zip"
    steps:
      - name: Download generated invoice fixtures
        uses: actions/download-artifact@v4
        with:
          name: einvoice-fixtures
          path: ci-artifacts

      - name: Set up Java 17
        uses: actions/setup-java@v4
        with:
          distribution: temurin
          java-version: "17"

      - name: Cache validator binaries
        id: cache-validators
        uses: actions/cache@v4
        with:
          path: /tmp/validators
          key: validators-${{ env.VERAPDF_VERSION }}-${{ env.MUSTANG_VERSION }}-${{ env.KOSIT_VALIDATOR_VERSION }}-${{ env.KOSIT_CONFIG_TAG }}

      - name: Install veraPDF, Mustangproject CLI, and KoSIT Validator
        if: steps.cache-validators.outputs.cache-hit != 'true'
        run: |
          mkdir -p /tmp/validators/kosit-config

          # 1. veraPDF 1.30.4
          curl -fsSL "https://software.verapdf.org/releases/1.30/verapdf-greenfield-${VERAPDF_VERSION}-installer.zip" -o /tmp/verapdf.zip
          unzip -q /tmp/verapdf.zip -d /tmp/verapdf-inst
          INSTALLER_JAR=$(find /tmp/verapdf-inst -name "verapdf-izpack-installer-*.jar" | head -n 1)
          cat <<'EOF' > /tmp/auto-install.xml
          <AutomatedInstallation langpack="eng">
            <com.izforge.izpack.panels.htmlhello.HTMLHelloPanel id="welcome"/>
            <com.izforge.izpack.panels.target.TargetPanel id="install_dir">
              <installpath>/tmp/validators/verapdf</installpath>
            </com.izforge.izpack.panels.target.TargetPanel>
            <com.izforge.izpack.panels.packs.PacksPanel id="sdk_pack_select">
              <pack index="0" name="veraPDF GUI" selected="false"/>
              <pack index="1" name="veraPDF Mac and *nix Scripts" selected="true"/>
              <pack index="2" name="veraPDF Corpus and Validation model" selected="false"/>
              <pack index="3" name="veraPDF Documentation" selected="false"/>
              <pack index="4" name="veraPDF Sample Plugins" selected="false"/>
            </com.izforge.izpack.panels.packs.PacksPanel>
            <com.izforge.izpack.panels.install.InstallPanel id="install"/>
            <com.izforge.izpack.panels.finish.FinishPanel id="finish"/>
          </AutomatedInstallation>
          EOF
          java -jar "$INSTALLER_JAR" /tmp/auto-install.xml

          # 2. Mustangproject CLI 2.27.0
          curl -fsSL "https://github.com/ZUGFeRD/mustangproject/releases/download/core-${MUSTANG_VERSION}/Mustang-CLI-${MUSTANG_VERSION}.jar" \
            -o /tmp/validators/Mustang-CLI.jar

          # 3. KoSIT Validator 1.6.3 + XRechnung 3.0.2 config (v2026-08-31)
          curl -fsSL "https://repo1.maven.org/maven2/org/kosit/validator/${KOSIT_VALIDATOR_VERSION}/validator-${KOSIT_VALIDATOR_VERSION}-standalone.jar" \
            -o /tmp/validators/kosit-validator.jar
          curl -fsSL "https://github.com/itplr-kosit/validator-configuration-xrechnung/releases/download/${KOSIT_CONFIG_TAG}/${KOSIT_CONFIG_ZIP}" \
            -o /tmp/kosit-config.zip
          unzip -q /tmp/kosit-config.zip -d /tmp/validators/kosit-config

      - name: Validate ZUGFeRD PDFs (veraPDF + Mustangproject)
        run: |
          set -euo pipefail
          for pdf in ci-artifacts/*.pdf; do
            echo "=== veraPDF (PDF/A-3b): $pdf ==="
            /tmp/validators/verapdf/verapdf --flavour 3b --format text "$pdf"
            echo "=== Mustangproject (ZUGFeRD 2.3): $pdf ==="
            java -Xmx1G -jar /tmp/validators/Mustang-CLI.jar \
              --action validate --no-notices --disable-file-logging --source "$pdf"
          done

      - name: Validate XRechnung 3.0 XMLs (KoSIT Validator)
        run: |
          set -euo pipefail
          java -Xmx1G -jar /tmp/validators/kosit-validator.jar \
            -s /tmp/validators/kosit-config/scenarios.xml \
            -r /tmp/validators/kosit-config \
            -o ci-artifacts/kosit-reports \
            -h ci-artifacts/*.xml
```

*Tip*: For `zugferd-xrechnung-hybrid.pdf`, also extract the embedded `xrechnung.xml` (via `Mustang-CLI.jar --action extract` or directly from the Rust test harness) and pass it through the KoSIT Validator step so hybrid B2G PDFs are verified against the exact official KoSIT XRechnung 3.0.2 ruleset in addition to veraPDF + Mustangproject.

---

## Primary Sources

1. KoSIT Validator CLI documentation & releases (`v1.6.3`): https://github.com/itplr-kosit/validator/blob/main/docs/cli.md and https://github.com/itplr-kosit/validator/releases
2. KoSIT XRechnung Validator Configuration (`v2026-08-31`, XRechnung 3.0.2): https://github.com/itplr-kosit/validator-configuration-xrechnung/releases and https://github.com/itplr-kosit/validator-configuration-xrechnung/blob/master/docs/usage.md
3. KoSIT XRechnung Schematron (`v2.6.0`, CII rules `BR-DE-*`, `BR-TMP-*`): https://github.com/itplr-kosit/xrechnung-schematron/blob/master/src/validation/schematron/cii/XRechnung-CII-validation.sch and https://github.com/itplr-kosit/xrechnung-schematron/releases
4. KoSIT XRechnung 3.0.2 English Summary (June 2024): https://xeinkauf.de/app/uploads/2024/10/XRechnung-EnglishSummary-v302.pdf
5. ZUGFeRD 2.3.2 / Factur-X 1.07.2 PDF/A-3 & XMP (`BR-HYBRID-*`) summary from official FeRD/FNFE-MPE spec: https://github.com/phax/kaltblut/blob/main/docs/2.3.2.md
6. CEN uncoupled CII D16B XSD element sequence table: https://docs.rs/en16931-formats/latest/src/en16931_formats/cii/order.rs.html
7. Mustangproject releases (`core-2.27.0`) & CLI flags: https://github.com/ZUGFeRD/mustangproject/releases/tag/core-2.27.0 and https://github.com/ZUGFeRD/mustangproject/blob/master/Mustang-CLI/src/main/java/org/mustangproject/commandline/Main.java
8. veraPDF 1.30.4 downloads: https://software.verapdf.org/releases/1.30/
9. Rust crates on crates.io (verified 2026-12-29): [`quick-xml` 0.43.0](https://crates.io/crates/quick_xml), [`rust_decimal` 1.43.0](https://crates.io/crates/rust_decimal), [`jiff` 0.2.37](https://crates.io/crates/jiff), [`time` 0.3.55](https://crates.io/crates/time), [`chrono` 0.4.46 (deprecated, RUSTSEC-2026-0543)](https://crates.io/crates/chrono).
10. §19 UStG Kleinunternehmer CII Category `E` + `BT-120` (no VATEX code) validated with KoSIT `v2026-08-31`: https://ctc-engine.com/de/anleitungen/schematron-e-rechnung and https://www.annehmbar.com/xrechnung-beispiel/kleinunternehmer
