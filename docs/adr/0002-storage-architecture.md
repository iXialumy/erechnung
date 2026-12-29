# Storage Architecture, Schema Conventions, and OS Paths

To replace the PowerShell prototype's ad-hoc `config.json` and `state.json` with durable, concurrent storage shared by the `iced` desktop GUI and `clap` batch CLI, we lock in the following persistence design (resolving [Decision: Storage architecture, schema, and OS paths (replacing JSON)](https://github.com/iXialumy/erechnung/issues/16)):

- **Persistence Engine & Migrations**: **SQLite via `rusqlite` (`bundled`, `backup`) + `rusqlite_migration`** (versions pinned in lockstep, using `PRAGMA user_version` migrations). Uses the single narrow bundled-SQLite `cc` exception from ADR 0001 to keep `erechnung-core` synchronous (no `tokio` runtime forced into GUI or CLI) with full relational integrity (`FOREIGN KEY`, `CHECK`, `UNIQUE`).
- **Concurrent GUI + CLI Safety**: Every opened connection enforces `busy_timeout(5s)`, `PRAGMA journal_mode = WAL`, `PRAGMA foreign_keys = ON`, and `PRAGMA synchronous = FULL`. All write operations use `BEGIN IMMEDIATE` transactions (never holding transactions across PDF/XML rendering), invoice numbers are allocated atomically via `INSERT ... ON CONFLICT DO UPDATE ... RETURNING`, and the GUI detects external CLI writes via `PRAGMA data_version`.
- **OS Paths & Optional Bootstrap**: `erechnung.db` lives in `directories::ProjectDirs::data_local_dir()` (`%LOCALAPPDATA%` on Windows, avoiding Roaming SMB profiles where WAL fails; UNC network `database_path` overrides are warned/rejected). An optional minimal `config.toml` (`toml` + `serde`) in `config_dir()` holds host-level bootstrap overrides only (`database_path`, `default_output_dir`, `log_level`), resolved with precedence `CLI flags > env vars > config.toml > ProjectDirs defaults`.
- **Deterministic Snapshot-Based History**: SQLite stores immutable invoice inputs (`invoice_snapshots`, frozen `layout_settings`, `template_version`) plus `output_path` and `sha256` — no duplicate archive folder or PDF BLOBs. Ledger viewing opens the original PDF at `output_path` via `hayro` when present, and falls back to deterministic `typst-render` from the stored snapshot if the file was moved or deleted.
- **Exact Numeric Representation**: Invoice and line totals (`net_minor`, `vat_minor`, `gross_minor`) are stored as exact 64-bit `INTEGER` minor units (allowing native SQL `SUM()` in ledger queries). Quantities, unit prices, and VAT rates (`quantity`, `unit_price`, `vat_rate`) are stored as canonical `TEXT` decimal strings round-tripping losslessly with `rust_decimal::Decimal` (never SQLite `REAL`).
- **Backups & Legacy Import**: Consistent live backups use SQLite `VACUUM INTO` (exposed in GUI and CLI `backup`). An optional one-time importer reads legacy `config.json` and `state.json` into SQLite; JSON is never used as active storage.

## Considered Options

- **`redb` (pure-Rust KV)**: Rejected because financial ledger filtering, foreign keys, atomic sequence/idempotency constraints, declarative migrations, and standard `sqlite3` inspection would all have to be hand-rolled.
- **`sqlx` / `diesel`**: Rejected to avoid forcing an async runtime (`tokio`) + `.sqlx` offline cache or heavy ORM proc-macros into an embedded local-file workspace.
- **PDF BLOBs in SQLite or app-managed `archive/` folder**: Rejected to avoid duplicating PDF bytes; immutable input snapshots take a few KB per invoice and cover preview fallback if `output_path` is moved.

## Consequences

- `erechnung-core` owns the SQLite connection bootstrap, `rusqlite_migration` list, and repository layer shared by both `erechnung-gui` and `erechnung-cli`.
- Upgrading `typst`/`krilla` or bundled fonts may change re-rendered PDF bytes vs. the original `sha256`; the legally issued original remains at `output_path`, and fallback views from snapshots should be clearly indicated in the GUI.
