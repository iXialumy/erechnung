# E-Rechnung Invoicing

Invoicing and e-invoicing domain for generating, previewing, archiving, and batch-executing German and EU EN 16931 electronic invoices.

## Language

### Parties & Master Data

**SellerProfile**:
An issuing business identity holding legal address, tax identifiers (Steuernummer and/or USt-IdNr.), contact details, and electronic address.
_Avoid_: Sender, Company, Issuer, Vendor

**BankAccount**:
A SEPA payment account (IBAN, optional BIC, bank name, account holder) belonging to a **SellerProfile**.
_Avoid_: Payout account, Payment method

**Client**:
A business or public-sector organization receiving an **Invoice**, including postal address, optional VAT ID, optional B2G Leitweg-ID, electronic address, and default billing terms.
_Avoid_: Customer, Buyer, Recipient, Account

### Templates & Layout

**LayoutPreset**:
A named set of visual DIN 5008 presentation parameters (margins, typography, accent color, logo, header/footer text, and column proportions) applied when rendering an **Invoice**.
_Avoid_: Theme, Style, Design

**InvoiceTemplate**:
A reusable blueprint linking a **SellerProfile**, a **Client**, a **LayoutPreset**, an **OutputMode**, a numbering prefix, payment terms, and default **LineItem** entries.
_Avoid_: Preset, Blueprint, Recurring invoice

### Invoices & Numbering

**Invoice**:
A Standard Invoice (UNTDID 1001 code `380`) in EUR requesting payment from a **Client** on behalf of a **SellerProfile**, moving from editable `Draft` to immutable `Finalized`.
_Avoid_: Bill, Document, Receipt

**LineItem**:
A single billed position on an **Invoice** or **InvoiceTemplate** with description, quantity, UN/ECE Rec. 20 unit code, net unit price, **TaxCategory**, VAT rate, and optional line-level discount or charge.
_Avoid_: Position, Entry, Row

**TaxCategory**:
An EN 16931 VAT classification (`S` standard, `E` §19 UStG Kleinunternehmer exempt, `AE` reverse charge, `K` intra-community, `G` non-EU export, `Z` zero-rated) determining tax calculation and mandatory legal notes.
_Avoid_: VAT mode, Tax type

**InvoiceSnapshot**:
The frozen, immutable copy of **SellerProfile**, **BankAccount**, **Client**, **LayoutPreset**, and **LineItem** inputs captured when an **Invoice** is finalized.
_Avoid_: Archive copy, Frozen invoice

**InvoiceSequence**:
An atomic, strictly monotonic counter scoped to a `(SellerProfile, prefix, year)` triple that allocates the next invoice number upon finalization.
_Avoid_: Counter, Number pool

**OutputMode**:
The e-invoice format emitted for a finalized **Invoice**: `ZugferdEn16931` (PDF/A-3b with `factur-x.xml`), `XRechnungXml` (standalone XRechnung 3.0 CII XML), or `ZugferdXRechnung` (PDF/A-3b with `xrechnung.xml`).
_Avoid_: Export format, Profile, Standard

### Batch Execution

**BatchJob**:
A stored recurring or manual billing definition linking an **InvoiceTemplate** to a period rule (`Monthly`, `Quarterly`, or `Manual`) for headless CLI execution.
_Avoid_: Schedule, Cron job, Task

**BatchRun**:
A recorded execution of a **BatchJob** for a specific `period_key` (for example `2026-12`), enforcing per-period idempotency unless explicitly forced.
_Avoid_: Job log, Execution, Run history
