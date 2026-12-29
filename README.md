# erechnung

Pure-Rust desktop application and headless batch CLI for creating compliant **ZUGFeRD 2.3 (Factur-X 1.07, EN 16931)** PDF/A-3b e-invoices and **XRechnung 3.0** CII XML invoices in customizable **DIN 5008** (Form A / Form B) layouts.

> The legacy Windows PowerShell 5.1 implementation remains preserved in git history and on branch `main`.

## Workspace Crates

- **`crates/erechnung-core`** — Domain model (`SellerProfile`, `BankAccount`, `Client`, `LayoutPreset`, `InvoiceTemplate`, `Invoice`, `LineItem`, `InvoiceSnapshot`, `InvoiceSequence`, `OutputMode`, `BatchJob`, `BatchRun`), EN 16931 / XRechnung mode-gated validation, UN/CEFACT CII D16B XML serializer, and SQLite (`rusqlite` WAL + `BEGIN IMMEDIATE`) persistence with immutable input snapshots.
- **`crates/erechnung-render`** — Isolated Typst (`0.15.1`) DIN 5008 renderer with bundled Liberation Sans fonts, `typst-render` live preview, `typst-pdf` PDF/A-3b export + incremental Factur-X XMP injector, and `hayro` PDF rasterizer for historical/final PDF viewing.
- **`crates/erechnung-cli`** — `clap`-based headless CLI (`batch list`, `batch run`, `invoice create`, `invoice export`, `backup`, `import-legacy`) with exit codes `0` (success), `1` (runtime/IO/DB), `2` (validation/usage), and `3` (partial batch failure).
- **`crates/erechnung-gui`** — Cross-platform desktop GUI (`iced 0.14` + `iced_aw 0.14`, `wgpu` + `tiny-skia` CPU fallback) implementing the Document-First Workspace (`Compose & Preview`, `Clients & Sellers`, `Ledger`, `Batch Jobs`, `Settings`).

## Building & Running

Requires Rust **1.92+** (edition 2024).

```bash
# Run the desktop GUI
cargo run -p erechnung-gui

# Inspect CLI subcommands
cargo run -p erechnung-cli -- --help
```

### Common CLI Commands

```bash
# List stored batch jobs and last run status
erechnung-cli batch list

# Validate and preview due batch jobs without burning invoice numbers
erechnung-cli batch run --due-only --dry-run

# Execute due batch jobs headlessly (e.g., from Task Scheduler / cron / launchd)
erechnung-cli batch run --due-only

# Create a consistent live SQLite backup (VACUUM INTO)
erechnung-cli backup ./erechnung-backup.db

# One-time import from legacy PowerShell config.json / state.json
erechnung-cli import-legacy --config ./config.json --state ./state.json
```

## Storage & Configuration

Application data is stored in SQLite (`erechnung.db`) in the OS-standard local data directory (`%LOCALAPPDATA%\erechnung` on Windows, `~/Library/Application Support/erechnung` on macOS, `$XDG_DATA_HOME/erechnung` on Linux). Optional host-level overrides (`database_path`, `default_output_dir`, `log_level`) can be provided via `config.toml`, environment variables (`ERECHNUNG_DB`, `ERECHNUNG_CONFIG`, `ERECHNUNG_OUTPUT_DIR`, `ERECHNUNG_LOG_LEVEL`), or CLI flags (`CLI > env > config.toml > OS defaults`).

## Verification & CI

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

`.github/workflows/rust-ci.yml` runs `cargo-deny`, `clippy`, and `cargo test` on **Windows, Ubuntu, and macOS**, plus a 6-fixture e-invoice validation gate using **veraPDF 1.30.4** (PDF/A-3b), **Mustangproject CLI 2.27.0** (ZUGFeRD / EN 16931), and **KoSIT Validator 1.6.3** (`XRechnung v2026-08-31`). `.github/workflows/release.yml` packages portable `.zip` / `.tar.gz` binaries on `v*` tags.

## Architecture Decisions

- [ADR 0001 — GUI Framework, PDF/A-3b Preview Engine, and Crate Policy](docs/adr/0001-gui-pdf-and-crate-policy.md)
- [ADR 0002 — Storage Architecture, Schema, and OS Paths](docs/adr/0002-storage-architecture.md)
- [Domain Glossary](GLOSSARY.md)
