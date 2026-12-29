# Research: Industry-Standard Rust Settings and Structured Data Storage

- **Ticket**: [iXialumy/erechnung#13](https://github.com/iXialumy/erechnung/issues/13)
- **Parent Map**: [iXialumy/erechnung#10](https://github.com/iXialumy/erechnung/issues/10)
- **Date**: 2026-12-29
- **Context**: Full Rust rebuild of `iXialumy/erechnung` (shared Cargo workspace core crate + pure-Rust desktop GUI + `clap` batch CLI; Windows primary, macOS & Linux supported), replacing the PowerShell 5.1 prototype's ad-hoc `config.json` and `state.json`.

---

## Executive Recommendation

Adopt **SQLite via `rusqlite` (`bundled`, `backup`) + `rusqlite_migration`** as the single structured store for all application settings, layout presets, master data, invoice history/ledger, atomic sequential counters, and stored batch jobs/schedules, paired with:

1. **`directories` (`ProjectDirs`)** for OS-standard storage locations — placing the SQLite database in **`data_local_dir()`** (specifically `%LOCALAPPDATA%` on Windows, avoiding roaming/network profiles).
2. **A minimal, optional `config.toml` bootstrap/override file (`toml` + `serde`)** in `config_dir()` strictly for host-level bootstrap parameters that must be known *before* opening SQLite (custom `database_path`, portable mode, machine-local `default_output_dir`, log level), overridden by environment variables and `clap` CLI flags.

### Why this stack wins for `erechnung`

- **Zero async runtime tax**: `rusqlite` is synchronous, fitting both a pure-Rust desktop GUI and a synchronous `clap` batch CLI without pulling `tokio` into the core crate.
- **Safe concurrent GUI + CLI access**: SQLite in **WAL mode** (`PRAGMA journal_mode = WAL`) with `busy_timeout`, `foreign_keys = ON`, and `BEGIN IMMEDIATE` write transactions supports concurrent reads and serialized atomic writes across separate GUI and CLI processes on Windows, macOS, and Linux.
- **Relational integrity for financial & batch data**: Multi-client master data, multi-line-item invoices, immutable issued-invoice snapshots, atomic monotonic numbering (`UPDATE ... RETURNING`), and stored batch schedules with idempotency constraints map naturally to SQL tables with foreign keys, `CHECK` constraints, and `UNIQUE` indexes.
- **Zero external runtime dependencies**: `rusqlite`'s `bundled` feature statically compiles and links an up-to-date SQLite C amalgamation via `libsqlite3-sys` on all three OSes.
- **Inspectable & backup-friendly**: Standard single-file SQLite format inspectable with `sqlite3` / DB Browser for SQLite, with consistent live backups via `VACUUM INTO` or the SQLite Online Backup API (`rusqlite` `backup` feature).

---

## Requirements Derived from the Domain

The PowerShell prototype (`config.example.json`, `src/ConfigState.ps1`) persisted a single seller/buyer/bank profile in `config.json` and a non-atomic year counter + billed-month map (`years`, `months`) in `state.json`. The Rust rebuild expands this to:

| Data Category | Access Pattern | Integrity / Concurrency Needs |
| --- | --- | --- |
| App & DIN 5008 layout settings / presets | Frequent reads by GUI live preview & PDF renderer; occasional writes | Typed schema, versioned defaults, instant reload |
| Seller profiles & bank accounts | Multi-profile CRUD in GUI; read by CLI | Relational links, validation constraints |
| Multi-client master data (incl. XRechnung Leitweg-ID, default rates/VAT) | Search/filter/CRUD in GUI; lookup by CLI | Indexed queries, soft-delete / archival |
| Reusable invoice & line-item templates | CRUD in GUI; referenced by batch jobs | Foreign keys to client/layout preset |
| Multi-line-item invoice history / ledger | Append + query by client, period, status, number | Immutable snapshot of issued seller/buyer/totals; exact decimal arithmetic (integer minor units or scaled integers) |
| Sequential invoice numbering | Read + increment on every finalized invoice (GUI or CLI) | **Strict atomicity & monotonicity** across concurrent GUI/CLI processes (no duplicate numbers, no lost increments) |
| Stored batch jobs, schedules & run history | Managed in GUI; **read & executed directly by `clap` CLI** | Concurrent GUI editing + CLI execution; idempotency guard per client/period (replacing `state.json`'s `months` map) |

---

## Comparison of Storage Architectures

### 1. Storage Engine & Crate Matrix

Crate metrics verified from [crates.io](https://crates.io/) and official repositories on 2026-12-29:

| Option | Crate & Latest Version | License / MSRV | Adoption (Total Downloads / Dependents) | Runtime Model | Concurrent GUI + CLI | Relational Queries & Constraints | Schema Migrations | Inspectability & Backup | Compile Footprint |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **SQLite (sync)** | [`rusqlite` `0.44.0`](https://crates.io/crates/rusqlite) + [`rusqlite_migration` `2.9.0`](https://crates.io/crates/rusqlite_migration) | MIT / Apache-2.0; MSRV 1.89 | 209M / 7,401 (`rusqlite`); 6.0M / 85 (`rusqlite_migration`) | **Sync** (no async runtime) | **Excellent** (WAL + `busy_timeout` + `BEGIN IMMEDIATE`) | **Full SQL**, FKs, `UNIQUE`, `CHECK`, indexes | **Built-in `PRAGMA user_version`**, atomic transactions, `validate()` test helper | **High** (`sqlite3` CLI, `VACUUM INTO`, online `Backup` API) | **Small** (compiles SQLite C amalgamation once; no proc-macros) |
| **SQLite (sync + refinery)** | [`rusqlite` `0.44.0`](https://crates.io/crates/rusqlite) + [`refinery` `0.10.0`](https://crates.io/crates/refinery) | MIT; MSRV 1.92 | 14.8M / 71 (`refinery`) | Sync | Excellent (same SQLite WAL) | Full SQL | Table-based (`refinery_schema_history`) + checksums via `embed_migrations!` proc-macro | High | Moderate (proc-macros + multi-DB abstractions) |
| **SQLite (async)** | [`sqlx` `0.9.1`](https://crates.io/crates/sqlx) (`sqlite`, `migrate`) | MIT OR Apache-2.0; MSRV 1.94 | 232M / 4,871 | **Async-only** (`tokio` / `async-std` / `smol`) | Good (WAL + pool, but `sqlx-sqlite` runs SQLite on a worker thread) | Full SQL + optional compile-time `query!` checks | Built-in `sqlx::migrate!` (`_sqlx_migrations` table) | High | **Heavy** (async runtime + proc-macros + `.sqlx` offline cache workflow) |
| **SQLite (ORM)** | [`diesel` `2.4.1`](https://crates.io/crates/diesel) (`sqlite`) | MIT OR Apache-2.0; MSRV 1.88 | 53.5M / 751 | Sync | Good (same SQLite WAL) | Full SQL via strongly-typed Rust DSL | `diesel_migrations` + external `diesel_cli` (`schema.rs`) | High | **Heavy** (heavy proc-macros, DSL boilerplate) |
| **Embedded KV (pure Rust)** | [`redb` `5.0.1`](https://crates.io/crates/redb) | MIT OR Apache-2.0; MSRV 1.90 | 21.2M / 690 | Sync (pure Rust, no C compiler) | **Supported since 4.5 / 5.x** via `ConcurrencyMode::MultiWriter` (byte-range locks on Win/macOS/Linux) | **None** (B-tree KV only; manual secondary indexes, joins, and uniqueness checks) | **Manual** (custom versioned serde structs + custom upgrade loops) | **Low** (opaque binary format; no standard CLI/SQL inspection or `.dump`) | **Very small** (pure Rust, minimal deps) |

---

### 2. Deep-Dive Trade-Off Analysis

#### A. `rusqlite` vs. `sqlx` (and `diesel`)

- **Why `rusqlite` beats `sqlx` here**:
  - `sqlx` is explicitly an async-first toolkit ([transact-rs/sqlx README](https://github.com/launchbadge/sqlx)). Its SQLite driver still links `libsqlite3-sys` (C FFI via `unsafe`) and offloads synchronous SQLite calls onto a background thread because SQLite's C API is synchronous. Pulling `sqlx` into `erechnung`'s shared core crate forces an async runtime (`tokio`) onto both the pure-Rust desktop GUI and the `clap` batch CLI purely to wrap an embedded local file.
  - `sqlx`'s headline feature—compile-time `query!` verification—requires either a live `DATABASE_URL` at compile time or maintaining a committed `.sqlx/` offline metadata cache regenerated on every schema/query edit. For an embedded desktop/CLI workspace with ~10 tables, unit/integration tests against an in-memory SQLite database (`Connection::open_in_memory()`) validate every query, constraint, and migration in milliseconds with zero build-time friction.
  - `rusqlite` exposes direct, ergonomic access to SQLite-specific primitives we actually need: `TransactionBehavior::Immediate` ([docs.rs/rusqlite `TransactionBehavior`](https://docs.rs/rusqlite/latest/rusqlite/enum.TransactionBehavior.html)), `Connection::busy_timeout` ([docs.rs/rusqlite `Connection`](https://docs.rs/rusqlite/latest/rusqlite/struct.Connection.html)), `PRAGMA` helpers, and the online `backup` module ([docs.rs/rusqlite `backup::Backup`](https://docs.rs/rusqlite/latest/rusqlite/backup/struct.Backup.html)).
- **Why `rusqlite` beats `diesel` here**:
  - `diesel` shines on large multi-backend server codebases, but introduces heavy proc-macro compile times, a complex type-level DSL, and `diesel_cli` codegen (`schema.rs`). Plain parameterized SQL in a small repository module inside `erechnung-core` is simpler, faster to compile, and easier to audit.

#### B. Migration Tooling: `rusqlite_migration` vs. `refinery`

- **`rusqlite_migration` (`2.9.0`)** ([docs.rs/rusqlite_migration](https://docs.rs/rusqlite_migration/latest/rusqlite_migration/)):
  - Stores the schema version in SQLite's built-in 32-bit `PRAGMA user_version` header field—no extra metadata table to parse on startup, zero proc-macros, `#[forbid(unsafe_code)]`, and tiny dependency footprint (`rusqlite` + `log`, optional `include_dir`).
  - Runs each migration atomically inside a transaction and provides `Migrations::validate()` so a single `#[test]` verifies that all migrations apply cleanly and pass `PRAGMA foreign_key_check` on an in-memory DB.
  - **Version-coupling caveat**: `rusqlite_migration` tracks `rusqlite`'s `0.x` minor bumps (e.g., `rusqlite_migration 2.9.0` depends on `rusqlite ^0.43.0`, while `rusqlite 0.44.0` shipped ~2 weeks later). Pin matching `rusqlite` and `rusqlite_migration` versions in the workspace `Cargo.toml` (or upgrade them together).
- **`refinery` (`0.10.0`)** ([docs.rs/refinery](https://docs.rs/refinery/latest/refinery/)):
  - Mature multi-DB migration runner with checksum verification in a `refinery_schema_history` table and `embed_migrations!` proc-macro.
  - Reasonable fallback if checksummed migration history or Rust-code migrations become necessary, but unnecessary overhead when SQLite is the sole backend.

#### C. Why Not `redb`?

- **`redb` (`5.0.1`)** is a high-quality, pure-Rust embedded ACID key-value store ([cberner/redb](https://github.com/cberner/redb)). Importantly, contrary to older assumptions, `redb` **does** support multi-process concurrency as of `4.5.0` / `5.x` via `ConcurrencyMode::MultiWriter` using byte-range file locks on Linux, macOS, and Windows ([docs.rs/redb `ConcurrencyMode`](https://docs.rs/redb/latest/redb/enum.ConcurrencyMode.html), [redb `docs/design.md`](https://github.com/cberner/redb/blob/master/docs/design.md)).
- However, `redb` is the wrong abstraction for `erechnung`:
  1. **No relational model or SQL**: Filtering invoice history by client, date range, payment status, or invoice number; enforcing foreign keys between templates, clients, and batch jobs; and enforcing unique `(seller, year, sequence)` or `(batch_job, service_period)` constraints would all have to be hand-rolled with manual secondary index tables.
  2. **Manual schema evolution**: Every struct change requires custom versioned serialization envelopes and hand-written migration loops instead of declarative SQL `ALTER TABLE` migrations.
  3. **Lock-protocol coupling across binaries**: `redb` enforces that all concurrently connected processes match both `ConcurrencyMode` and the exact lock-protocol generation (`DatabaseError::LockProtocolMismatch`) ([docs.rs/redb `ConcurrencyMode`](https://docs.rs/redb/latest/redb/enum.ConcurrencyMode.html)); upgrading the GUI and CLI independently or inspecting the file with an older tool fails to open.
  4. **Low inspectability**: Opaque binary format—users and developers cannot inspect or debug records with standard tools like `sqlite3` or DB Browser for SQLite, nor export via SQL `.dump` / `VACUUM INTO`.

---

## Concurrent GUI + CLI Safety (SQLite WAL Architecture)

When the desktop GUI is open and the user (or OS scheduler like Windows Task Scheduler / cron / `launchd`) runs the `clap` batch CLI against the same database file, both processes share SQLite safely if the core crate enforces a strict connection bootstrap and transaction discipline:

### 1. Mandatory Connection Bootstrap (Every Connection, GUI & CLI)

Execute on every newly opened `rusqlite::Connection`:

```rust
conn.busy_timeout(Duration::from_secs(5))?;
conn.pragma_update(None, "journal_mode", "WAL")?;
conn.pragma_update(None, "foreign_keys", "ON")?;
conn.pragma_update(None, "synchronous", "FULL")?; // or NORMAL (see trade-off below)
```

- **`PRAGMA journal_mode = WAL`** ([SQLite WAL docs](https://sqlite.org/wal.html)): Persistent in the database header. Readers do not block writers and a writer does not block readers across separate processes on the same host. The GUI can render live previews and browse invoice history while the CLI commits a batch run.
- **`busy_timeout(Duration::from_secs(5))`** ([SQLite `busy_timeout`](https://sqlite.org/pragma.html#pragma_busy_timeout), [docs.rs/rusqlite `Connection::busy_timeout`](https://docs.rs/rusqlite/latest/rusqlite/struct.Connection.html)): Instructs SQLite's busy handler to sleep and retry when another process holds the single writer lock. (Note: `rusqlite` currently defaults to 5000ms, but docs note this may change—always set it explicitly.)
- **`PRAGMA foreign_keys = ON`**: Per-connection setting in SQLite; required to enforce referential integrity.
- **`PRAGMA synchronous = FULL` vs. `NORMAL`** ([SQLite `synchronous`](https://www.sqlite.org/pragma.html)):
  - In WAL mode, `synchronous = NORMAL` is safe from database corruption and durable across application crashes, but a committed transaction could roll back on an abrupt OS crash/power loss.
  - `synchronous = FULL` guarantees full ACID durability even across power loss. Because `erechnung` is a low-write-frequency invoicing app (dozens of writes, not thousands/sec), **`FULL` is recommended** for financial ledger durability at negligible latency cost.

### 2. Avoiding `SQLITE_BUSY` Deadlocks: Always Use `BEGIN IMMEDIATE` for Writes

SQLite's default `BEGIN DEFERRED` starts as a read transaction and upgrades to a write lock on the first `INSERT`/`UPDATE`. If two processes both start `DEFERRED` transactions, read, and then attempt to upgrade to a write lock, SQLite detects a deadlock and returns `SQLITE_BUSY` **immediately without waiting for `busy_timeout`** ([SQLite Transaction docs](https://sqlite.org/lang_transaction.html)).

**Rule for `erechnung-core`**:
- Every mutating repository method must open its transaction with `conn.transaction_with_behavior(TransactionBehavior::Immediate)` ([docs.rs/rusqlite `TransactionBehavior`](https://docs.rs/rusqlite/latest/rusqlite/enum.TransactionBehavior.html)).
- Keep write transactions short: never hold an open SQLite transaction while rendering PDFs, generating XML, or waiting on user input.

### 3. Atomic Sequential Invoice Numbering

In the PowerShell prototype (`src/ConfigState.ps1`), sequential numbering read `state.json`, incremented in memory, generated the PDF, and wrote `state.json` back—vulnerable to race conditions if two runs overlap.

In SQLite, allocate the invoice number and persist the invoice record **atomically inside a single `BEGIN IMMEDIATE` transaction**:

```sql
-- Atomically increment and return next counter for (seller_id, prefix, year)
INSERT INTO invoice_sequences (seller_id, prefix, year, last_number)
VALUES (?1, ?2, ?3, 1)
ON CONFLICT (seller_id, prefix, year)
DO UPDATE SET last_number = last_number + 1
RETURNING last_number;
```

- Because `BEGIN IMMEDIATE` serializes writers across both GUI and CLI, two concurrent runs can never receive the same invoice number.
- Combine this with a `UNIQUE (seller_id, invoice_number)` constraint on `invoices` as defense-in-depth.
- Generate the ZUGFeRD XML & PDF/A-3b artifact **before** committing or commit a `draft` -> `finalized` state transition so failed PDF generation never burns a sequence gap.

### 4. GUI Freshness When CLI Writes

When the CLI commits new invoices or batch runs while the GUI is open:
- SQLite's `PRAGMA data_version` increments whenever *another* connection modifies the database ([SQLite `data_version`](https://sqlite.org/pragma.html)).
- The GUI can cheaply poll `PRAGMA data_version` on window focus or a light timer (or watch the DB directory) to refresh its ledger/job views automatically without keeping a read transaction open.

---

## OS-Standard Paths & Cross-Platform Behavior

### 1. `directories` (`6.0.0`) Path Mapping

Use [`directories`](https://crates.io/crates/directories) (`6.0.0`, MIT/Apache-2.0, 94M downloads, 3,420 dependents) via `ProjectDirs::from("", "erechnung", "erechnung")` (or an appropriate reverse-DNS qualifier/org). Per [`ProjectDirs` documentation](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html) and [dirs-dev/directories-rs](https://github.com/dirs-dev/directories-rs):

| Purpose | `ProjectDirs` Method | Windows (Primary) | macOS | Linux (XDG) |
| --- | --- | --- | --- | --- |
| **SQLite DB (`erechnung.db`, `-wal`, `-shm`)** | **`data_local_dir()`** | `%LOCALAPPDATA%\<org>\<app>\data` (`FOLDERID_LocalAppData`) | `~/Library/Application Support/<project>` | `$XDG_DATA_HOME/<app>` (`~/.local/share/<app>`) |
| **Optional `config.toml` bootstrap** | `config_dir()` | `%APPDATA%\<org>\<app>\config` (`FOLDERID_RoamingAppData`) | `~/Library/Application Support/<project>` | `$XDG_CONFIG_HOME/<app>` (`~/.config/<app>`) |
| **Caches / temp preview artifacts** | `cache_dir()` | `%LOCALAPPDATA%\<org>\<app>\cache` | `~/Library/Caches/<project>` | `$XDG_CACHE_HOME/<app>` (`~/.cache/<app>`) |

### 2. Critical Windows, macOS & Linux Considerations

1. **Windows: Use `data_local_dir()` (`%LOCALAPPDATA%`), NOT `data_dir()` (`%APPDATA%\Roaming`) for SQLite**:
   - In corporate Windows environments with Roaming User Profiles or Folder Redirection, `%APPDATA%\Roaming` is synchronized over SMB/network shares.
   - SQLite WAL mode explicitly **does not work over network filesystems** because the `-shm` wal-index file requires host-local shared memory (`mmap`) ([SQLite WAL docs](https://sqlite.org/wal.html), [SQLite WAL Format](https://sqlite.org/walformat.html)).
   - Placing `erechnung.db` in `data_local_dir()` keeps it on the local drive by default. If a user overrides `database_path` to a UNC path (`\\server\share\...`), the core crate should detect and reject/warn clearly rather than silently risking corruption.
2. **Windows: Antivirus & File Locking with `-wal`/`-shm`**:
   - Windows Defender / AV scanners occasionally briefly lock newly created `-wal` or `-shm` sidecar files. Setting `busy_timeout(Duration::from_secs(5))` absorbs transient OS lock contention cleanly.
   - Always call `std::fs::create_dir_all(parent)` before `Connection::open` (`directories` intentionally does not create directories).
3. **Windows: Build-Time C Compilation (`rusqlite` `bundled`)**:
   - `rusqlite` with `features = ["bundled", "backup"]` compiles SQLite's C amalgamation using `cc` and the MSVC toolchain (`cl.exe`), which is already required for standard `x86_64-pc-windows-msvc` Rust builds—no external `sqlite3.dll` to ship or locate at runtime.
4. **macOS & Linux**:
   - On macOS, `Application Support` is standard and excluded from iCloud Desktop/Documents sync (preventing cloud-sync corruption of live WAL files).
   - On Linux, XDG env vars (`XDG_DATA_HOME`, `XDG_CONFIG_HOME`) work out of the box, which also makes headless CLI / CI testing trivial to isolate.

---

## Minimal TOML Bootstrap & Override Layer

**Recommendation: Yes — keep a tiny, optional `config.toml` parsed with [`toml` `1.2.3`](https://crates.io/crates/toml) + `serde`, strictly for bootstrap & machine-local overrides.**

### Strict Boundary: What Goes Where

| Layer | Stored In | Contents |
| --- | --- | --- |
| **Bootstrap / Host Overrides** | Optional `config.toml` in `config_dir()` (never required to exist) | `database_path` (custom/portable DB location), `default_output_dir` (machine-local PDF output folder), `log_level` |
| **All Application & Domain State** | **SQLite (`erechnung.db`)** | App & DIN 5008 layout settings/presets, seller profiles, bank accounts, clients, templates, invoice history & line items, atomic sequential counters, stored batch jobs, schedules & run logs |

### Resolution Precedence (GUI & CLI)

1. Explicit CLI flags (`--db <path>`, `--config <path>`, `--output-dir <path>`)
2. Environment variables (`ERECHNUNG_DB`, `ERECHNUNG_CONFIG`, `ERECHNUNG_OUTPUT_DIR`)
3. Optional `config.toml` (only if present)
4. OS-standard defaults from `directories::ProjectDirs`

This enables portable installations, automated integration tests, and headless CI/scheduled CLI runs without duplicating domain state into flat config files. (No heavy layered-config crate like `figment` or `config` is needed; a 40-line typed struct with `toml::from_str` + `clap` `env` attributes is simpler and avoids extra dependencies.)

---

## Backup, Export, Inspectability & Legacy Import

1. **Consistent Live Backups (GUI "Backup Database" & CLI `backup` subcommand)**:
   - Use SQLite's **`VACUUM INTO ?1`** ([SQLite `VACUUM INTO`](https://sqlite.org/lang_vacuum.html)): produces a single, compacted, self-contained `.db` file (with no `-wal`/`-shm` sidecars required and deleted pages purged) while the GUI or CLI remains open.
   - Alternatively, `rusqlite`'s `backup` feature (`Connection::backup`) supports incremental progress callbacks for GUI progress bars ([docs.rs/rusqlite `Connection::backup`](https://docs.rs/rusqlite/latest/rusqlite/struct.Connection.html)).
   - Never recommend raw file-copying `erechnung.db` while the app is open, as copying without `-wal` loses uncommitted WAL frames or yields a corrupt snapshot.
2. **Human-Readable Export / Portability**:
   - Standard `sqlite3 erechnung.db .dump` works out of the box for full SQL export.
   - Domain-level CSV/ledger export (e.g., invoice register for tax advisor) is a straightforward `SELECT` query in `erechnung-core`.
3. **One-Time Legacy Import**:
   - An optional CLI/GUI importer can read the legacy PowerShell `config.json` and `state.json` (validating with the same rules as `src/ConfigState.ps1`) and insert the seller, buyer, bank, template, and year sequence counters into SQLite inside a single transaction—keeping JSON strictly as an optional one-time import format, never as active storage.

---

## Recommended Logical Schema Sketch

To confirm how cleanly all Map #10 requirements fit into a single SQLite database:

- `app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL)` — typed app preferences (active seller/preset IDs, UI preferences).
- `layout_presets (id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, is_default INTEGER NOT NULL, ...)` — DIN 5008 layout parameters (margins, fonts, accent color, logo blob/path, footer text).
- `seller_profiles (id INTEGER PRIMARY KEY, name, subtitle, street, postal_code, city, country_code, vat_id, tax_number, email, phone, ...)` + `bank_accounts (id, seller_id FK, bank_name, account_holder, iban, bic, is_default)`.
- `clients (id INTEGER PRIMARY KEY, name, street, postal_code, city, country_code, vat_id, leitweg_id, email, default_hourly_rate_minor, default_vat_bps, default_payment_term_days, archived_at)`.
- `invoice_templates (id INTEGER PRIMARY KEY, name, seller_id FK, client_id FK, layout_preset_id FK, prefix, payment_term_text, ...)` + `invoice_template_lines (id, template_id FK, sort_order, description_template, unit_code, quantity_scaled, unit_price_minor, vat_bps)`.
- `invoice_sequences (seller_id FK, prefix TEXT, year INTEGER, last_number INTEGER NOT NULL, PRIMARY KEY (seller_id, prefix, year))` — atomic monotonic numbering.
- `invoices (id INTEGER PRIMARY KEY, seller_id FK, client_id FK, invoice_number TEXT NOT NULL, profile TEXT NOT NULL CHECK (profile IN ('zugferd_en16931', 'xrechnung')), status TEXT NOT NULL, issue_date TEXT, due_date TEXT, service_period_start TEXT, service_period_end TEXT, currency TEXT NOT NULL, net_minor INTEGER, vat_minor INTEGER, gross_minor INTEGER, output_path TEXT, sha256 TEXT, created_at TEXT, UNIQUE (seller_id, invoice_number))` + `invoice_snapshots (invoice_id PK/FK, seller_name, seller_street, ..., seller_vat_id, buyer_name, buyer_street, ..., buyer_leitweg_id, bank_iban, bank_bic)` + `invoice_line_items (id, invoice_id FK, sort_order, description, quantity_scaled, unit_code, unit_price_minor, vat_bps, line_net_minor)`.
  - *Note on monetary storage*: Store monetary amounts as exact **64-bit integer minor units** (e.g., euro cents) and rates/quantities as fixed-scale integers (e.g., basis points `1900` for `19.00%`, milli-units for hours)—never SQLite `REAL` (IEEE-754 float)—to guarantee exact commercial rounding (Half Away From Zero) and EN 16931 / XRechnung mathematical consistency.
- `batch_jobs (id INTEGER PRIMARY KEY, name UNIQUE NOT NULL, template_id FK, enabled INTEGER NOT NULL, schedule_kind TEXT NOT NULL, schedule_expr TEXT, default_hours_scaled INTEGER, output_dir_override TEXT, updated_at TEXT)` + `batch_job_runs (id INTEGER PRIMARY KEY, batch_job_id FK, period_key TEXT NOT NULL, invoice_id FK, status TEXT NOT NULL, error_message TEXT, started_at TEXT, finished_at TEXT, UNIQUE (batch_job_id, period_key))` (enforcing idempotent per-period execution unless explicitly forced, directly replacing `state.json`'s `months` guard).

---

## Recommended Crate Stack for `erechnung-core`

```toml
[dependencies]
rusqlite = { version = "0.43", features = ["bundled", "backup"] } # pin in lockstep with rusqlite_migration
rusqlite_migration = "2.9"
directories = "6.0"
toml = "1.2"
serde = { version = "1", features = ["derive"] }
```

*(Note: Once `rusqlite_migration` releases a version targeting `rusqlite 0.44`, bump both together.)*

---

## Primary Sources

- SQLite Write-Ahead Logging (WAL): https://sqlite.org/wal.html
- SQLite WAL-mode File Format (`-shm` shared memory): https://sqlite.org/walformat.html
- SQLite Transactions (`DEFERRED` vs. `IMMEDIATE` vs. `EXCLUSIVE`): https://sqlite.org/lang_transaction.html
- SQLite `PRAGMA` Statements (`busy_timeout`, `synchronous`, `foreign_keys`, `data_version`): https://www.sqlite.org/pragma.html
- SQLite `VACUUM INTO`: https://sqlite.org/lang_vacuum.html
- `rusqlite` crate & repository: https://crates.io/crates/rusqlite, https://github.com/rusqlite/rusqlite, https://docs.rs/rusqlite/latest/rusqlite/
- `rusqlite` `TransactionBehavior`: https://docs.rs/rusqlite/latest/rusqlite/enum.TransactionBehavior.html
- `rusqlite` `Connection` (`busy_timeout`, `backup`, `restore`): https://docs.rs/rusqlite/latest/rusqlite/struct.Connection.html
- `rusqlite_migration` crate & docs: https://crates.io/crates/rusqlite_migration, https://docs.rs/rusqlite_migration/latest/rusqlite_migration/
- `refinery` crate & docs: https://crates.io/crates/refinery, https://docs.rs/refinery/latest/refinery/
- `sqlx` crate, repository & SQLite driver docs: https://crates.io/crates/sqlx, https://github.com/launchbadge/sqlx, https://docs.rs/sqlx/latest/sqlx/sqlite/
- `diesel` crate & changelog: https://crates.io/crates/diesel, https://diesel.rs/changelog/
- `redb` crate, `ConcurrencyMode` & design doc: https://crates.io/crates/redb, https://docs.rs/redb/latest/redb/enum.ConcurrencyMode.html, https://github.com/cberner/redb/blob/master/docs/design.md
- `directories` crate & `ProjectDirs` docs: https://crates.io/crates/directories, https://docs.rs/directories/latest/directories/struct.ProjectDirs.html, https://github.com/dirs-dev/directories-rs
- `toml` crate: https://crates.io/crates/toml
