# Pure-Rust GUI Framework, PDF/A-3b + Preview Engine, and Crate Policy

To rebuild `iXialumy/erechnung` as a cross-platform (Windows primary, macOS and Linux supported) pure-Rust desktop application and batch CLI for ZUGFeRD 2.3 (EN 16931) and XRechnung (B2G), we lock in the following foundational stack and dependency rules (resolving [Decision: Pure-Rust GUI framework, PDF/A-3b + preview engine, and crate policy](https://github.com/iXialumy/erechnung/issues/15)):

- **Desktop GUI**: `iced` (`0.14.0`, `MIT`) with its built-in `wgpu` GPU renderer and `tiny-skia` CPU software fallback, `iced_aw` (`0.14.1`, `MIT`) for community form widgets (color/date pickers), `rfd` (`0.18`, `MIT`, `default-features = false, features = ["xdg-portal"]` for pure-Rust Linux dialogs), and `open` (`5.4`, `MIT`). We chose `iced` for its Elm-style unidirectional state architecture and out-of-the-box CPU fallback on Windows machines without a DX12/Vulkan GPU.
- **PDF/A-3b & Live Preview**: `typst` + `typst-pdf` + `typst-render` (`0.15.1`, `Apache-2.0`) isolated in a dedicated `erechnung-render` workspace crate, paired with a ~150-LOC PDF 1.7 incremental-update XMP injector (`pdf-writer` / `xmp-writer`) for Factur-X `pdfaExtension:schemas` + `fx:*` metadata until `typst/typst#5667` ships. `.typ` templates remain strictly internal to `erechnung-render` (parametrized by typed Rust `InvoiceDocument` and `LayoutSettings` structs; no raw user-editable `.typ` files in v1). Live editing uses `typst-render` (~10–35 ms, 100% frame parity with `typst-pdf`), complemented by `hayro` (`0.10.0`, `MIT OR Apache-2.0`) in v1 for an optional "Inspect final PDF" and historical ledger PDF viewer.
- **Crate Policy ("industry-standard dependencies only")**:
  1. **Permissive OSI licenses only**: `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `CC0-1.0` (no copyleft or attribution-bearing non-OSI licenses).
  2. **Published `crates.io` releases only**: no git dependencies on `main`, no yanked or experimental crates, active maintenance, established ecosystem adoption, and a workspace-pinned MSRV.
  3. **100% pure Rust, zero external runtime binaries, system SDKs, or `cc` C-amalgamation builds** — with a **single narrow exception for bundled SQLite only** (keeping `rusqlite` `bundled` viable for the storage decision).
  4. **Enforced in CI** via `cargo-deny` (`deny.toml` checking licenses, RustSec advisories, and banned/yanked crates).

## Considered Options

- **`egui` + `eframe` + `egui_extras`**: Higher adoption and more built-in dense-form widgets (`TableBuilder`, `DragValue`, AccessKit), but immediate-mode architecture and no built-in CPU software fallback led us to choose `iced`.
- **`slint`**: Mature `1.x` semver and OS-styled chrome, rejected for non-permissive licensing (`GPL-3.0-only` or attribution-bearing `LicenseRef-Slint-Royalty-free-2.0`).
- **`gpui` + `gpui-component`**: Rejected for heavy dependency footprint (160+ direct deps), no MSRV guarantee, Windows `fxc.exe` shader compiler requirement, and no CPU fallback.
- **`krilla` + `parley` + `hayro` (without `typst`)**: Leaner compile footprint and native custom XMP in upcoming `krilla 0.9`, rejected because it requires building and maintaining a ~500–800 LOC custom DIN 5008 multi-page table and pagination layout engine in Rust.
- **`printpdf`**: Rejected because its PDF/A-3b and `invoice` features are marked experimental with high API churn and no production raster previewer.

## Consequences

- `erechnung-gui` implements a thin `iced::widget::canvas::Program` viewport for smooth zoom/pan preview over `typst-render` / `hayro` RGBA bitmaps; upstream AccessKit screen-reader support (`iced-rs/iced#552`) is accepted as a post-v1 upgrade.
- Isolating Typst in `erechnung-render` prevents GUI/domain/storage edits from recompiling the Typst compiler (~60–90 s clean release build, ~15–25 MB binary overhead).
- Once `typst` exposes `krilla`'s native custom XMP API (`typst/typst#5667`), the ~150-LOC incremental XMP injector can be deleted without changing any public crate API.
- `cargo-deny` (`deny.toml`) will gate all future crate additions in CI, enforcing the permissive license list and pure-Rust policy (with bundled SQLite as the sole `cc` exception).
