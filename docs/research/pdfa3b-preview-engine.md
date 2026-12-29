# Research: Rust-Native PDF/A-3b Generation, ZUGFeRD Embedding, and Live Preview Engines

- **Ticket**: [iXialumy/erechnung#12](https://github.com/iXialumy/erechnung/issues/12)
- **Parent Map**: [iXialumy/erechnung#10](https://github.com/iXialumy/erechnung/issues/10)
- **Date**: 2026-12-29
- **Baseline inspected**: `src/PdfA3Writer.ps1`, `assets/sRGB.icc`, `assets/fonts/LiberationSans-{Regular,Bold}.ttf`, `.github/workflows/ci.yml`

---

## Executive Summary & Recommendation

**Primary Recommendation: `typst` + `typst-pdf` + `typst-render` (v0.15.1, Apache-2.0) paired with a ~150-LOC PDF 1.7 incremental-update XMP injector (`pdf-writer` / `xmp-writer`) for the Factur-X / ZUGFeRD `pdfaExtension:schemas` + `fx:*` metadata block.**

Why this stack wins for `iXialumy/erechnung`:

1. **Full declarative layout engine out of the box**: Map #10 requires multi-client, multi-line-item invoices (multi-page overflow, repeating table headers, page totals), user-tunable DIN 5008 visual properties (margins, typography, colors, logo, headers/footers, column widths, custom notes), and layout presets. Typst provides all of this natively in pure Rust without writing a custom pagination and table layout engine.
2. **Sub-50 ms pixel-accurate live preview in any pure-Rust GUI**: `typst` (`comemo` incremental memoization) + `typst-render` (`tiny-skia` CPU rasterization) renders `PagedDocument` pages directly into premultiplied RGBA8888 `Pixmap` buffers with **zero PDF serialization round-trip** during interactive editing, while guaranteeing 100% layout parity with `typst-pdf` (both consume the same `PagedDocument` frames).
3. **Proven PDF/A-3b compliance via `krilla`**: `typst-pdf` delegates PDF emission to `krilla` (`PdfStandard::A_3b` → `krilla::configure::Validator::A3b`), automatically handling the sRGB ICC `OutputIntent`, TrueType/OTF font subsetting and `ToUnicode` CMaps, `/AF`, `/AFRelationship /Alternative`, `/EmbeddedFiles`, and `/Subtype /text#2Fxml`.
4. **Clean, temporary bridge for the one remaining Typst gap**: As of `typst 0.15.1` (Dec 2026), custom XMP metadata ([`typst/typst#5667`](https://github.com/typst/typst/issues/5667)) is still open. Appending a PDF 1.7 incremental update that replaces the Catalog's uncompressed `/Metadata` stream with the merged XMP + Factur-X PDFAExtension schema (the exact pattern already shipped and validated in `typstgen` v0.4–0.6.5) passes **veraPDF (`--flavour 3b`)** and **Mustangproject (`--action validate --no-notices`)**, and deletes cleanly once `typst 0.16+` exposes `krilla`'s newly merged custom XMP API ([`LaurenzV/krilla#486`](https://github.com/LaurenzV/krilla/pull/486)).
5. **100% pure Rust, cross-platform, zero external runtime binaries**: Bundles `assets/fonts/LiberationSans-*.ttf` via `include_bytes!` (no system `fontconfig` or external Chrome/wkhtmltopdf/LaTeX/PDFium binaries on Windows, macOS, or Linux).

**Strong Runner-Up / Fallback: `krilla` (v0.9 once released, or git pin of PR #486) + `parley` (v0.14.0) + `hayro` (v0.10.0).**
- Choose this only if Cargo compile-time / binary size of embedding the Typst compiler proves unacceptable *and* the team is willing to write and maintain a ~500–800 LOC custom DIN 5008 multi-page table/pagination layout engine in Rust. Once `krilla 0.9` lands ([`LaurenzV/krilla#523`](https://github.com/LaurenzV/krilla/issues/523)), it requires **zero XMP post-processing**, and `hayro` provides ~12–25 ms true-PDF WYSIWYG preview.

**Rejected**: `printpdf` 0.14.0 (new `invoice` feature and `azul` HTML layout are explicitly marked experimental, high API churn with yanked 0.13.0, weak preview story), raw `pdf-writer` (re-invents `krilla` + layout), and `pdfium-render` / headless Chrome / LaTeX (violates pure-Rust / no-external-binary constraint).

---

## 1. Existing Repo Baseline & Hard Compliance Gates

Inspection of the current PowerShell 5.1 prototype (`src/PdfA3Writer.ps1`, `assets/`, `.github/workflows/ci.yml`) establishes the exact normative baseline that the Rust rebuild must preserve and extend to multi-page / customizable invoices:

| Requirement | Current Baseline (`src/PdfA3Writer.ps1` & `.github/workflows/ci.yml`) | Normative Basis |
|---|---|---|
| **PDF version & header** | `%PDF-1.7` + 4 binary comment bytes `> 127` (`0xE2 0xE3 0xCF 0xD3`), Trailer `/ID [<hex> <hex>]` | ISO 19005-3 § 6.1.2, § 6.1.3 |
| **OutputIntent & ICC** | `/Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB)` + `/DestOutputProfile` (`assets/sRGB.icc`, 3,268 B, `/N 3`) | ISO 19005-3 § 6.2.3 |
| **Font embedding** | Embedded TrueType fonts (`assets/fonts/LiberationSans-{Regular,Bold}.ttf`, OFL) with `/ToUnicode` CMap | ISO 19005-3 § 6.2.11 |
| **Embedded XML (`/AF`)** | Catalog `/AF [ <filespec> ]` + `/Names << /EmbeddedFiles >>`; FileSpec `/F (factur-x.xml) /UF (factur-x.xml) /AFRelationship /Alternative`; Stream `/Type /EmbeddedFile /Subtype /text#2Fxml /Params << /Size ... /ModDate ... >>` | ISO 19005-3 § 6.8; Factur-X 1.07 / ZUGFeRD 2.3 § 6.2 (note: `/Alternative` for EN 16931; `xrechnung.xml` if embedding XRechnung profile) |
| **XMP Metadata** | Uncompressed `/Type /Metadata /Subtype /XML` stream with `pdfaid:part=3`, `pdfaid:conformance=B`, synchronized `/Info` fields, and `pdfaExtension:schemas` declaring `urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#` (`fx:DocumentType=INVOICE`, `fx:DocumentFileName=factur-x.xml`, `fx:Version=1.0`, `fx:ConformanceLevel=EN 16931`) | ISO 19005-3 § 6.6; Factur-X 1.07 § 6.2 |
| **CI Gate 1** | `veraPDF --flavour 3b --format text` (greenfield 1.26.5 in CI, 0 failed rules) | `.github/workflows/ci.yml` L90 |
| **CI Gate 2** | `java -jar Mustang-CLI.jar --action validate --no-notices --source <pdf>` (Mustang 2.16.2 in CI, 0 errors) | `.github/workflows/ci.yml` L92 |

---

## 2. Comparison Matrix: Rust PDF/A-3b Generation Stacks

All crate versions, licenses, MSRVs, and capabilities verified against crates.io, docs.rs, and upstream GitHub repositories as of **2026-12-29**.

| Criterion | `typst` + `typst-pdf` + `typst-render` | `krilla` + `parley` + `hayro` | `pdf-writer` + `xmp-writer` + `hayro` | `printpdf` (`invoice` feature) |
|---|---|---|---|---|
| **Latest crates.io version** | `0.15.1` (2026-07-17) | `krilla 0.8.2` (2026-06-04; PR `#486` on `main` Nov 2026) / `parley 0.14.0` / `hayro 0.10.0` | `pdf-writer 0.16.0` (2026-12-14) / `xmp-writer 0.3.4` (2026-12-14) | `0.14.0` (2026-12-19; `0.13.0` yanked) |
| **License** | `Apache-2.0` | `MIT OR Apache-2.0` | `MIT OR Apache-2.0` | `MIT AND BSD-3-Clause` |
| **MSRV** | Rust 1.92 | `krilla`/`hayro` 1.92; `parley` 1.96 | Rust 1.88 | Rust 1.88 |
| **Downloads (crates.io)** | `typst` 5.85M / `typst-pdf` 5.36M / `typst-render` 770K | `krilla` 6.38M / `parley` 9.85M / `hayro` 10.08M | `pdf-writer` 12.62M / `xmp-writer` 8.96M | `printpdf` 5.03M |
| **PDF/A-3b (`OutputIntent`, fonts, `/AF`)** | **Native** (via `krilla` `Validator::A3b`; `#pdf.attach` sets `/AF`, `/AFRelationship`, `/Subtype`, `ModDate`) | **Native** (`Validator::A3b`, `EmbeddedFile` + `AssociationKind::Alternative`) | Manual (you implement font subsetting, CMaps, ICC, `/AF`) | **Native** (`PdfConformance::A3_2012_PDF_1_7`, `add_einvoice_attachment`), marked **Experimental** |
| **Factur-X XMP PDFAExtension** | **Gap today** ([`typst#5667`](https://github.com/typst/typst/issues/5667) open); bridged cleanly by ~150-LOC PDF 1.7 incremental update | **Native on `main`** ([`krilla#486`](https://github.com/LaurenzV/krilla/pull/486), awaiting `0.9.0` release per [`krilla#523`](https://github.com/LaurenzV/krilla/issues/523)) | **Native** (`xmp-writer` `extension_schemas()`) | **Native** (`XmpMetadata::extensions` + `EInvoiceFormat::FacturX`) |
| **Layout / Multi-page Tables / Styling** | **Full typesetting engine** (DIN 5008 multi-page tables, repeating headers, logos, SVG/PNG, presets) | **None** (2D canvas only; must build table/pagination engine atop `parley`) | **None** (low-level PDF object writer only) | Optional `html` feature uses `azul-layout` (v0.0.24) + `rust-fontconfig`; otherwise low-level `Op` list |
| **Live Preview Latency (1–3 pp A4)** | **~10–35 ms** (`comemo` incremental + `typst-render` / `tiny-skia`, no PDF round-trip) | **~15–30 ms** (`krilla` PDF build + `hayro` `RenderCache` rasterize) | **~15–30 ms** (`pdf-writer` + `hayro`) | No built-in rasterizer (SVG export "only works for some files"); requires `hayro` |
| **Pure Rust / Cross-platform** | **Yes** (zero C/C++ runtime deps; embedded fonts via `include_bytes!`) | **Yes** (zero C/C++ runtime deps) | **Yes** (zero C/C++ runtime deps) | Partial if `html` enabled (`rust-fontconfig`, `azul` churn); pure Rust with `default-features = false` |
| **veraPDF 3b + Mustang Gate** | **Pass** (with incremental XMP update; proven by `typstgen` + `krilla` veraPDF tests) | **Pass** (`krilla` `#486` verified 0 failed rules on veraPDF 1.30.4) | **Pass** (if implemented carefully; high footgun surface) | Tested in `printpdf` 0.14.0 CI, but README warns forbidden content still fails veraPDF |

---

## 3. Detailed Evaluation of PDF/A-3b Generation Candidates

### 3.1 `typst` + `typst-pdf` + `typst-render` (Recommended)

- **Primary sources**:
  - Workspace & versions: [`typst/typst/Cargo.toml`](https://github.com/typst/typst/blob/main/Cargo.toml) (v0.15.1, Apache-2.0, MSRV 1.92)
  - PDF backend: [`crates/typst-pdf/Cargo.toml`](https://github.com/typst/typst/blob/main/crates/typst-pdf/Cargo.toml) (depends directly on `krilla` and `krilla-svg`)
  - Attachment handling: [`crates/typst-pdf/src/attach.rs`](https://github.com/typst/typst/blob/main/crates/typst-pdf/src/attach.rs)
  - Metadata handling: [`crates/typst-pdf/src/metadata.rs`](https://github.com/typst/typst/blob/main/crates/typst-pdf/src/metadata.rs)
  - PDF/A-3b exposure: [`typst/typst#7038`](https://github.com/typst/typst/pull/7038) (merged Oct 2025, `PdfStandard::A_3b`)
  - Custom XMP tracking issue: [`typst/typst#5667`](https://github.com/typst/typst/issues/5667) (open as of 2026-12-29)
  - Production precedent: [`typstgen` E-invoices guide](https://casoon.github.io/typstgen/docs/guides/e-invoices/) (v0.4.0–0.6.5)

**How it works in our architecture**:
- Our shared core crate implements a minimal in-memory `typst::World` (zero disk I/O, zero `typst` CLI binary) that supplies:
  1. Bundled fonts (`assets/fonts/LiberationSans-Regular.ttf`, `LiberationSans-Bold.ttf`, plus any user-selected font bytes) via `include_bytes!`.
  2. Built-in DIN 5008 Typst invoice template(s) parametrized by a typed Rust `LayoutSettings` + `InvoiceData` JSON/dict injected as virtual file bytes (`sys.inputs` or virtual `/invoice.json`).
  3. On PDF export only, the validated EN 16931 CII XML (`factur-x.xml` or `xrechnung.xml`) as a virtual file attached via `#pdf.attach("factur-x.xml", relationship: "alternative", mime-type: "text/xml", description: "Factur-X / ZUGFeRD 2.3 EN 16931 Invoice XML")`.
- `typst_pdf::attach_files` maps `AttachedFileRelationship::Alternative` directly to `krilla::embed::AssociationKind::Alternative` and sets `modification_date`, `mime_type`, and `description`, which `krilla`'s `Validator::A3b` enforces.
- **Bridging the custom XMP gap (`typst#5667`)**:
  - `typst-pdf` 0.15.1 emits a fully valid PDF/A-3b document with `pdfaid:part=3`, `pdfaid:conformance=B`, sRGB `OutputIntent`, subsetted fonts, and `/AF` + `/EmbeddedFiles` — missing only the Factur-X `pdfaExtension:schemas` and `fx:*` properties in the `/Metadata` XMP packet.
  - A ~150-line post-processor in our core crate locates the Catalog object and its `/Metadata` stream in the `typst-pdf` output, merges the Factur-X `pdfaExtension:schemas` + `fx:DocumentType` / `fx:DocumentFileName` / `fx:Version` / `fx:ConformanceLevel` into the existing XMP RDF packet (preserving `pdfaid`, `dc:*`, `xmp:*`, `pdf:Producer` so `/Info` ↔ XMP sync stays intact), and appends a standard **PDF 1.7 incremental update** (new uncompressed `/Metadata` stream object, updated Catalog pointing to the new `/Metadata` ref, incremental `xref` table, trailer with `/Prev`, `/Root`, `/Info`, `/ID`, `startxref`, `%%EOF`).
  - This exact incremental-update pattern leaves Typst's generated bytes intact, is 100% legal under ISO 19005-3 (PDF/A-3b explicitly permits incremental updates), and is already proven in production by [`typstgen`](https://casoon.github.io/typstgen/docs/guides/e-invoices/).
  - **Upgrade path**: Once `krilla` 0.9+ is released and `typst-pdf` exposes `#pdf.metadata(...)` ([`typst#5667`](https://github.com/typst/typst/issues/5667)), the ~150-LOC incremental update module can be deleted with no change to templates, GUI, or CLI.

**Risks & mitigations**:
- *Compile time & dependency footprint*: Embedding `typst` + `typst-pdf` + `typst-render` adds significant cold compile time (~60–90 s clean release build) and binary size (~15–25 MB). Mitigation: isolate Typst behind a dedicated workspace crate (e.g., `erechnung-render`) so GUI/domain/storage edits do not recompile Typst.
- *Template drift vs. XML*: Both the Typst template and the CII XML generator consume the exact same Rust `InvoiceDocument` struct (single source of truth for totals, VAT, dates, IBAN, line items), eliminating PDF/XML divergence.

---

### 3.2 `krilla` + `parley` + `hayro` (Strong Runner-Up / Fallback)

- **Primary sources**:
  - `krilla` crates.io: [`crates.io/crates/krilla`](https://crates.io/crates/krilla) (v0.8.2, MIT OR Apache-2.0, 6.38M downloads, MSRV 1.92)
  - PDF/A-3 spec checklist: [`LaurenzV/krilla/crates/krilla/src/configure/PDF_A3.md`](https://github.com/LaurenzV/krilla/blob/main/crates/krilla/src/configure/PDF_A3.md)
  - Embedded files: [`LaurenzV/krilla/crates/krilla/src/interchange/embed.rs`](https://github.com/LaurenzV/krilla/blob/main/crates/krilla/src/interchange/embed.rs)
  - Custom XMP merged PR: [`LaurenzV/krilla#486`](https://github.com/LaurenzV/krilla/pull/486) (merged 2026-11-21, supersedes `#408`)
  - Release tracking for `#486`: [`LaurenzV/krilla#523`](https://github.com/LaurenzV/krilla/issues/523) (reports 0 failed rules on veraPDF 1.30.4 across ~1,000 PDF/A-3b files with Factur-X XMP; blocking deps `pdf-writer 0.16.0` and `xmp-writer 0.3.4` released 2026-12-14)
  - `parley` crates.io: [`crates.io/crates/parley`](https://crates.io/crates/parley) (v0.14.0, Apache-2.0 OR MIT, 9.85M downloads, MSRV 1.96)

**Strengths**:
- `krilla` is the **industry-standard pure-Rust PDF/A-3b generator** (authored by Typst core developer Laurenz Stampfl and powering `typst-pdf` itself).
- Built-in compile/finish-time `Validator::A3b` rejects non-compliant operations before emitting bytes, handles TrueType/OTF font subsetting (`subsetter` + `skrifa`), sRGB ICC `OutputIntent`, `/AF`, `/AFRelationship`, and (on `main` / upcoming `0.9.0`) native custom XMP via `Metadata::custom_xmp_schema` and `Metadata::custom_xmp_property`.
- Much leaner dependency tree and faster compilation than embedding the full Typst compiler.

**Why it is runner-up rather than primary**:
- `krilla` is strictly a **2D drawing surface → PDF serializer**, not a layout engine. It has no paragraph wrapping, no table column auto-sizing, no multi-page table header repetition, and no automatic page breaking.
- Supporting multi-line-item invoices with user-tunable margins, font sizes, column widths, logos, and custom notes (Map #10) would require integrating `parley` (which also raises MSRV to 1.96) and building/maintaining a custom ~500–800 LOC DIN 5008 layout + pagination engine in Rust.
- Additionally, `krilla 0.9.0` (containing PR `#486`) is not yet published on crates.io as of 2026-12-29 (requiring either a git dependency or the same incremental XMP workaround against `0.8.2`).

---

### 3.3 `pdf-writer` + `xmp-writer` (Low-Level Building Blocks Only)

- **Primary sources**:
  - [`crates.io/crates/pdf-writer`](https://crates.io/crates/pdf-writer) (v0.16.0, 2026-12-14, MIT OR Apache-2.0, 12.62M downloads, MSRV 1.88)
  - [`crates.io/crates/xmp-writer`](https://crates.io/crates/xmp-writer) (v0.3.4, 2026-12-14, MIT OR Apache-2.0, 8.96M downloads)

**Assessment**:
- Both crates are rock-solid, zero-bloat primitives from the Typst team and directly power `krilla` and `typst-pdf`.
- Writing a full invoice generator directly on `pdf-writer` (a Rust port of `src/PdfA3Writer.ps1`) would force us to hand-roll TrueType/OTF font subsetting, glyph shaping, `ToUnicode` CMaps, PNG/JPEG logo embedding (with PDF/A-safe alpha handling), color management, and multi-page layout — strictly inferior to using `krilla` or `typst-pdf` which already sit on top of `pdf-writer`.
- **Recommended role**: Use `pdf-writer` / `xmp-writer` only for the small incremental-update XMP injector in the `typst-pdf` pipeline (until `typst#5667` ships).

---

### 3.4 `printpdf` (Evaluated & Rejected)

- **Primary sources**:
  - [`crates.io/crates/printpdf`](https://crates.io/crates/printpdf) (v0.14.0, 2026-12-19, MIT AND BSD-3-Clause, 5.03M downloads, MSRV 1.88)
  - [`fschutt/printpdf/CHANGELOG.md`](https://github.com/fschutt/printpdf/blob/master/CHANGELOG.md) (v0.14.0 adds `invoice` feature, `PdfDocument::add_einvoice_attachment`, CI with veraPDF + Mustang + KoSIT; v0.13.0 yanked 2026-11-25)
  - [`docs.rs/printpdf/latest/printpdf/einvoice`](https://docs.rs/printpdf/latest/printpdf/einvoice/index.html) and [`examples/einvoice.rs`](https://github.com/fschutt/printpdf/blob/master/examples/einvoice.rs)
  - [`fschutt/printpdf/README.md`](https://github.com/fschutt/printpdf)

**Why it looks tempting — and why we reject it**:
- `printpdf 0.14.0` (released 10 days ago) added a dedicated `printpdf::einvoice` module (`EInvoiceFormat::FacturX`, `FacturXProfile::En16931` / `XRechnung`) and CI validation with veraPDF, Mustangproject, and KoSIT.
- However, it fails the **maturity, stability, and preview** criteria for a long-lived desktop app:
  1. **Experimental & high-churn**: Its own README lists PDF/A-3b, `invoice`, HTML-to-PDF, and SVG rendering under *"Experimental features"*, notes that `printpdf` *"does not convert colors or remove forbidden content"* and *"a file with forbidden content still fails veraPDF"*, and `0.13.0` was yanked with breaking `Op`/`PdfDocument` changes in `0.14.0`.
  2. **Fragile default HTML/layout stack**: `default = ["html"]` pulls in `azul-core` / `azul-css` / `azul-layout` (`0.0.24`), `rust-fontconfig`, `allsorts-azul`, and `lopdf 0.48.0`. Disabling `html` removes all layout capabilities, leaving only manual `Op` streams.
  3. **No production live-preview rasterizer**: Built-in SVG rendering *"only works for some files"*, so `hayro` is still required for GUI preview anyway.

---

## 4. Live Preview Engine Evaluation (Pure-Rust GUI)

Because Map #10 mandates a **pure-Rust desktop GUI** (e.g., `egui`, `iced`, `slint`, or `gpui` — no WebView/JS), the preview widget needs an in-memory RGBA8888 bitmap per page (uploaded as a GPU texture) with **<100 ms** end-to-end latency when adjusting invoice fields or DIN 5008 layout sliders.

| Preview Engine | Version & License | How It Renders | Latency (1–3 pp A4 invoice) | WYSIWYG Parity with Exported PDF | Verdict |
|---|---|---|---|---|---|
| **`typst-render`** (`tiny-skia`) | `0.15.1`, `Apache-2.0` ([Cargo.toml](https://github.com/typst/typst/blob/main/crates/typst-render/Cargo.toml), [lib.rs](https://github.com/typst/typst/blob/main/crates/typst-render/src/lib.rs)) | Renders `typst_layout::Page` directly to `tiny_skia::Pixmap` at arbitrary PPI (`RenderOptions`) | **~10–35 ms** (incremental `comemo` re-layout + CPU rasterization, no PDF round-trip) | **Pixel-accurate** (same `PagedDocument` frames as `typst-pdf`) | **Recommended** with `typst` stack |
| **`hayro`** (`vello_cpu`) | `0.10.0`, `MIT OR Apache-2.0` ([crates.io](https://crates.io/crates/hayro), [PR #1706](https://github.com/LaurenzV/hayro/pull/1706)) | Pure-Rust CPU PDF parser + rasterizer (1,500+ regression PDFs from `pdf.js` & `PDFBox`, glyph-cached `RenderCache`) | **~12–25 ms/page** (e.g. `pdfbox 1084`: 12 ms, `pdf.js issue5644`: 23 ms with `RenderCache`) | **100% true-PDF WYSIWYG** (renders the exact exported PDF bytes) | **Recommended** if using `krilla` (or as optional "Inspect final PDF" mode) |
| **`tiny-skia` direct canvas** | `0.12.0`, `BSD-3-Clause` ([crates.io](https://crates.io/crates/tiny-skia)) | Direct 2D CPU path/shape drawing (no built-in text rendering) | **<5 ms** | **Poor** (separate code path from PDF writer → high drift risk) | **Reject** as standalone previewer (use only via `typst-render`) |
| **`pdfium-render`** | C++ `libpdfium` FFI | Wraps Google PDFium binary | ~5–15 ms | 100% | **Reject** (requires external C++ binary / FFI packaging per OS/arch) |

### Interactive Latency Strategy (GUI Integration)

To keep the pure-Rust GUI at a locked 60–120 FPS even while dragging sliders (margins, font size, column widths):
1. Run `typst::compile(&world)` + `typst_render::render(page, &opts)` on a dedicated background worker thread (debounced/coalesced to latest state so stale frames are dropped).
2. Render the live preview at viewport scale (`144 PPI` / `2×` HiDPI; lower to `96 PPI` during continuous slider drag if needed, then sharpen to `144–216 PPI` on release).
3. Upload the resulting `tiny_skia::Pixmap` (`width`, `height`, `&[u8]` premultiplied RGBA — un-premultiply if the chosen GUI toolkit expects straight alpha) directly to a GPU texture handle.
4. Only invoke `typst_pdf::pdf(...)` + incremental Factur-X XMP injection when the user clicks **Export / Save / Batch Run** (or triggers an explicit "Validate PDF/A-3b" check).

---

## 5. XRechnung (B2G) & ZUGFeRD 2.3 Dual-Mode Notes

Map #10 requires both **ZUGFeRD 2.3 / Factur-X 1.07 (EN 16931)** hybrid PDF/A-3b and **XRechnung (B2G)** in v1:
- **Standalone XRechnung (standard B2G submission)**: Pure CII or UBL XML validated by the **KoSIT validator** — no PDF required, though the desktop app still previews a human-readable invoice via `typst-render`.
- **Hybrid ZUGFeRD 2.3 — EN 16931 profile**: Embedded filename `factur-x.xml`, `/AFRelationship /Alternative`, `fx:DocumentFileName = factur-x.xml`, `fx:Version = 1.0`, `fx:ConformanceLevel = EN 16931`.
- **Hybrid ZUGFeRD 2.3 — XRechnung profile** (when embedding XRechnung CII inside PDF/A-3b): Embedded filename `xrechnung.xml`, `/AFRelationship /Alternative`, `fx:DocumentFileName = xrechnung.xml`, `fx:Version = 1.0`, `fx:ConformanceLevel = XRECHNUNG` (matching Factur-X 1.07 / ZUGFeRD 2.3 and verified by Mustangproject + KoSIT).

Our incremental XMP injector should take a small enum (`HybridProfile::En16931 | HybridProfile::XRechnung`) so both hybrid profiles are first-class and covered by CI tests against **veraPDF (`--flavour 3b`)**, **Mustangproject (`--action validate --no-notices`)**, and **KoSIT**.

---

## 6. Actionable Next Steps for Implementation

1. **Workspace crate boundary**: Create a dedicated `crates/erechnung-pdf` (or `crates/erechnung-render`) crate encapsulating `typst` + `typst-pdf` + `typst-render` + the ~150-LOC `pdf-writer`/`xmp-writer` Factur-X incremental XMP injector behind a clean Rust API:
   - `render_preview(&InvoiceDocument, &LayoutSettings, ppi: f32) -> Result<Vec<RgbaPage>>`
   - `export_pdfa3b(&InvoiceDocument, &LayoutSettings, &HybridXml) -> Result<Vec<u8>>`
2. **Early CI spike**: As the first build slice for `erechnung-pdf`, port the existing DIN 5008 Variant A layout to a bundled `.typ` template, embed `assets/fonts/LiberationSans-*.ttf`, attach the EN 16931 XML, apply the incremental XMP update, and run the existing `.github/workflows/ci.yml` gates (`veraPDF --flavour 3b` + `Mustang-CLI --action validate --no-notices`).
3. **Track upstream removal of the XMP shim**: Watch [`LaurenzV/krilla#523`](https://github.com/LaurenzV/krilla/issues/523) (`krilla 0.9.0`) and [`typst/typst#5667`](https://github.com/typst/typst/issues/5667) (`#pdf.metadata`); once shipped, drop the incremental XMP post-processor without changing any public crate API.
