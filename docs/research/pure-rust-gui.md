# Research: Pure-Rust Desktop GUI Frameworks for Live Invoice Preview and Settings Editor

> **Ticket**: [iXialumy/erechnung#11](https://github.com/iXialumy/erechnung/issues/11)  
> **Parent Map**: [iXialumy/erechnung#10](https://github.com/iXialumy/erechnung/issues/10) — *Rust Desktop App & Batch CLI for ZUGFeRD 2.3 & XRechnung*  
> **Date**: 2026-12-29  
> **Status**: Complete (throwaway research branch `research/pure-rust-gui`; do not merge)

---

## 1. Executive Summary & Recommendation

**Recommendation: `egui` + `eframe` + `egui_extras` (`0.38.x`, `MIT OR Apache-2.0`)**, paired with **`rfd` (`0.18.x`, `MIT`)** for native file dialogs and **`open` (`5.4.x`, `MIT`)** for launching exported PDFs in the OS viewer/print dialog.

### Why `egui` / `eframe` Wins for `erechnung`

1. **Unmatched pure-Rust maturity & adoption**: `egui` (39.68M total / 14.85M recent downloads on crates.io; 33.1k GitHub stars) and `eframe` (31.28M total / 12.02M recent downloads) are the de facto industry standard for pure-Rust desktop tooling ([crates.io/egui](https://crates.io/crates/egui), [crates.io/eframe](https://crates.io/crates/eframe)).
2. **Best-fit ergonomics for a live settings editor + split-pane invoice preview**: Immediate-mode UI eliminates callback/message-enum boilerplate for dense parameter tuning (DIN 5008 margin sliders, `DragValue` numeric scrubbers, built-in `color_edit_button_srgba`, font/template pickers, dynamic add/remove line items) and ships resizable split panels (`egui::Panel::left`/`right` + `CentralPanel`), virtualized tables (`egui_extras::TableBuilder`), and GPU texture updates (`TextureHandle::set`) out of the box.
3. **Permissive, friction-free licensing & pure-Rust build**: Dual-licensed `MIT OR Apache-2.0` with no copyleft obligations, no mandatory attribution widgets, no C++/Qt/GTK/Skia toolchains, and no Windows `fxc.exe` shader-compiler requirement.
4. **Cross-platform Windows-first reliability**: `eframe` runs reactively by default (zero idle CPU), follows OS light/dark themes (`ThemePreference::System`), enables AccessKit screen-reader integration by default, and supports both `wgpu` (DX12/Vulkan/Metal) and `glow` (OpenGL) rendering backends.

### Runner-Up Summary

- **2nd — `iced` (`0.14.0`, `MIT`)**: Best pure-Rust retained/Elm-architecture alternative, with built-in `tiny-skia` CPU fallback and strong reactive rendering in `0.14.0`. Held back by missing built-in widgets needed here (no color picker, no date picker, basic non-virtualized `table`), verbose TEA boilerplate for large settings forms, and unmerged screen-reader accessibility ([iced-rs/iced#552](https://github.com/iced-rs/iced/issues/552), Draft PR [#1849](https://github.com/iced-rs/iced/pull/1849)).
- **3rd — `slint` (`1.19.1`, `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR Commercial`)**: Only candidate with `1.x` semver stability and OS-styled widgets (`fluent`, `cupertino`, `material`). Ruled out as primary pick due to **non-permissive licensing** (copyleft GPLv3 or proprietary Royalty-free 2.0 requiring visible `AboutSlint` / badge attribution) and `.slint` DSL bridging overhead for dynamic multi-line-item forms and custom zoom/pan viewports.
- **4th — `gpui` + `gpui_platform` + `gpui-kit` (`0.3.0` / `1.2.0`, `Apache-2.0`)**: High-performance GPU architecture powering Zed, with 75+ widgets via Longbridge's `gpui-kit`/`gpui-component`. Too heavy and volatile today for a lean invoicing tool: pre-1.0 with **no MSRV guarantee** (tracks latest stable Rust), **77 direct deps** in `gpui` + **86 direct deps** in `gpui-component`, Windows `--release` dependency on Windows SDK `fxc.exe` (Direct3D 11), and no software rendering fallback.

---

## 2. Evaluation Criteria (from Issues #10 & #11)

| Requirement | Concrete Need in `erechnung` |
|---|---|
| **Pure Rust, no WebView/JS** | No Electron, Tauri, `wry`, or embedded browser engines. |
| **Live invoice preview** | Split-pane layout; smooth zoom/pan; crisp high-DPI A4 raster/SVG/PDF rendering; fast debounced re-render while adjusting DIN 5008 settings. |
| **Forms, tables & fine-tuning** | Multi-client selector, dynamic multi-line-item editor, sliders/numeric inputs, font/color/margin pickers, and sortable/scrollable invoice history/ledger. |
| **Cross-platform (Windows primary)** | Reliable Windows binaries (MSVC, HiDPI, standard GPU/driver compatibility), plus macOS & Linux (Wayland/X11). |
| **Native OS integration** | Native file open/save dialogs, OS light/dark theme following, accessibility, and printing/export workflow. |
| **Maturity & hygiene** | Industry-standard adoption, active maintenance, permissive license (`MIT`/`Apache-2.0`), manageable dependency tree and compile times. |

---

## 3. Quantitative Snapshot (Primary Sources, Verified 2026-12-29)

All crate versions, download counts, licenses, MSRV values, and direct dependency counts were queried directly from the [crates.io API](https://crates.io/api/v1/crates/) and GitHub API on **2026-12-29**.

| Framework / Crate | Latest Version | Updated | Total Downloads | Recent Downloads (90d) | GitHub Stars | License (SPDX) | MSRV | Direct Normal Deps (Req / Opt) |
|---|---|---|---|---|---|---|---|---|
| **`egui`** | `0.38.1` | 2026-12-15 | 39,676,568 | 14,850,321 | 33,128 ([emilk/egui](https://github.com/emilk/egui)) | `MIT OR Apache-2.0` | `1.95` | 16 (11 / 5) |
| **`eframe`** | `0.38.1` | 2026-12-15 | 31,279,583 | 12,018,496 | *(same repo)* | `MIT OR Apache-2.0` | `1.95` | 36 (24 / 12) |
| **`egui_extras`** | `0.38.1` | 2026-12-15 | 16,026,662 | 4,333,082 | *(same repo)* | `MIT OR Apache-2.0` | `1.95` | 14 (6 / 8) |
| **`iced`** | `0.14.0` | 2025-12-07 | 4,160,962 | 1,310,611 | 32,410 ([iced-rs/iced](https://github.com/iced-rs/iced)) | `MIT` | `1.88` | 12 (8 / 4) |
| **`slint`** | `1.19.1` | 2026-11-24 | 3,804,774 | 2,013,555 | 25,170 ([slint-ui/slint](https://github.com/slint-ui/slint)) | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | `1.95` | 21 (9 / 12) |
| **`gpui`** | `0.3.0` | 2026-12-09 | 1,334,169 | 1,021,022 | 9,203 ([zed-industries/gpui](https://github.com/zed-industries/gpui)) | `Apache-2.0` | None (latest stable) | 77 (60 / 17) |
| **`gpui_platform`** | `0.3.0` | 2026-12-09 | 564,221 | 564,221 | *(same repo)* | `Apache-2.0` | None | 10 (9 / 1) |
| **`gpui-component`** | `1.2.0` | 2026-12-28 | 1,800,645 | 1,645,541 | 24,112 ([longbridge/gpui-kit](https://github.com/longbridge/gpui-kit)) | `Apache-2.0` | None | 86 (40 / 46) |

*Supporting pure-Rust ecosystem crates (framework-agnostic):*

| Crate | Version | Updated | Total Downloads | Recent Downloads | License | Role |
|---|---|---|---|---|---|---|
| **`rfd`** | `0.18.0` | 2026-11-07 | 62,783,839 | 30,449,453 | `MIT` | Native file dialogs (Win32 COM, AppKit, xdg-portal/GTK) |
| **`open`** | `5.4.5` | 2026-10-22 | 89,972,070 | 33,695,230 | `MIT` | Open exported PDF in OS default viewer / print workflow |
| **`resvg`** | `0.51.0` | 2026-12-07 | 58,246,784 | 30,530,419 | `Apache-2.0 OR MIT` | High-fidelity pure-Rust SVG rasterizer |
| **`tiny-skia`** | `0.12.0` | 2026-02-02 | 103,549,651 | 52,789,029 | `BSD-3-Clause` | Pure-Rust 2D CPU rasterizer |
| **`hayro`** | `0.10.0` | 2026-12-07 | 10,153,422 | 7,424,206 | `Apache-2.0 OR MIT` | Pure-Rust PDF rasterizer (if previewing generated PDF bytes directly) |

---

## 4. Deep-Dive Comparison of Top 4 Candidates

### 4.1 `egui` + `eframe` + `egui_extras` (Recommended)

- **Architecture & Repaint Model**: Immediate-mode UI backed by `winit` + `wgpu` (default) or `glow` (OpenGL opt-in) ([eframe README](https://github.com/emilk/egui/blob/main/crates/eframe/README.md), [eframe Cargo.toml](https://github.com/emilk/egui/blob/main/crates/eframe/Cargo.toml)). Contrary to common misconceptions about immediate-mode GUIs, `eframe` defaults to **reactive repainting** — it only runs layout/tessellation on input events, animations, or explicit `ctx.request_repaint()` calls, keeping idle CPU usage at ~0% ([emilk/egui README](https://github.com/emilk/egui/blob/main/README.md), [backend_panel.rs](https://github.com/emilk/egui/blob/master/crates/egui_demo_app/src/backend_panel.rs)).
- **Live Invoice Preview Ergonomics**:
  - **Split panes**: Built-in `egui::Panel::left("editor").resizable(true)` + `egui::CentralPanel::default()` gives a smooth drag-resizable split view in a few lines ([docs.rs/egui Panel](https://docs.rs/egui/latest/egui/containers/panel/struct.Panel.html)).
  - **Zoom & Pan**: `egui::Scene` provides built-in mouse-wheel zoom and click-drag pan ([docs.rs/egui Scene](https://docs.rs/egui/latest/egui/containers/struct.Scene.html)). Note an important primary-source caveat: `Scene` warns that zooming >1.0 blurs tessellated text ([emilk/egui#4813](https://github.com/emilk/egui/issues/4813)). For an invoice preview, the clean solution is to upload a DPI-scaled RGBA page bitmap via `Context::load_texture` / `TextureHandle::set` ([docs.rs/egui TextureHandle](https://docs.rs/egui/latest/egui/struct.TextureHandle.html)) and re-rasterize off-thread when zoom settles (see Section 6). `egui_extras` also includes optional `image` and `resvg` loaders ([docs.rs/egui_extras](https://docs.rs/crate/egui_extras/latest)).
- **Forms, Tables & Layout Controls**:
  - Built-in `Slider`, `DragValue` (drag-scrubbing numeric inputs with suffix units like `mm` or `€`), `ComboBox`, `TextEdit`, `Checkbox`, and `egui::widgets::color_picker::color_edit_button_srgba` ([docs.rs/egui color_picker](https://docs.rs/egui/latest/egui/widgets/color_picker/index.html)).
  - `egui_extras::TableBuilder` supports fixed headers, resizable columns, striping, row selection, and **virtualized rows** via `body.rows(...)` so an invoice ledger with thousands of records lays out only visible rows ([docs.rs/egui_extras TableBuilder](https://docs.rs/egui_extras/latest/egui_extras/struct.TableBuilder.html)).
- **Cross-Platform & Native Integration**:
  - Default `eframe` features enable `accesskit`, `clipboard`, `system_fonts`, `wayland`, `x11`, and `wgpu` ([eframe Cargo.toml](https://github.com/emilk/egui/blob/main/crates/eframe/Cargo.toml)).
  - OS light/dark theme detection is built in via `ThemePreference::System` and `Context::system_theme()` ([docs.rs/egui ThemePreference](https://docs.rs/egui/latest/egui/enum.ThemePreference.html)).
  - On Windows, `wgpu` targets DX12/Vulkan with no extra C++ SDK or `fxc.exe` needed; enabling `glow` provides an OpenGL fallback if needed on older hardware/VMs.
  - On Linux, requires only standard X11/Wayland dev libs (`libxcb-*`, `libxkbcommon-dev`) for building ([eframe README](https://github.com/emilk/egui/blob/main/crates/eframe/README.md)).
- **Trade-Offs & Limitations**:
  - **Non-native visual chrome**: Widgets have `egui`'s custom look rather than native WinUI/AppKit controls (fully themeable via `egui::Style` / `Visuals`, which produces a cohesive cross-platform tool UI).
  - **Pre-1.0 churn**: Minor releases (`0.37` → `0.38`) include breaking API changes ([docs.rs/egui](https://docs.rs/egui/latest/egui/)). Mitigated by pinning `0.38` in `Cargo.toml`.
  - **Complex RTL/bidi text editing**: `egui` adopted `harfrust` shaping in `0.35`, which improved Latin/combining clusters ([emilk/egui#8088](https://github.com/emilk/egui/pull/8088)), but right-to-left scripts (Arabic/Hebrew) still have open caret/ordering issues ([emilk/egui#8576](https://github.com/emilk/egui/issues/8576)). Not a blocker for German/EU ZUGFeRD & XRechnung invoicing, where text is Latin/European.
  - **Single-pass layout quirks**: Complex auto-sizing grids can exhibit 1-frame jitter on first appearance if widths aren't constrained; easily avoided with explicit column sizing in `TableBuilder` and `egui::Grid`.

---

### 4.2 `iced` (`0.14.0`, `MIT`)

- **Architecture & Status**: Retained-style, Elm-inspired (TEA: `State`, `Message`, `update`, `view`, `Subscription`) pure-Rust GUI ([iced-rs/iced](https://github.com/iced-rs/iced)). Version `0.14.0` (published 2025-12-07) was a major milestone adding reactive rendering, IME support, system theme reactions, `table` and `grid` widgets, concurrent image decoding, headless testing, and `comet` devtools ([iced 0.14.0 release](https://github.com/iced-rs/iced/releases/tag/0.14.0)). Active development continues on `master` (last commit Dec 2026; `0.15` milestone at 91% in Dec 2026, [iced 0.15 milestone](https://github.com/iced-rs/iced/milestone/26)).
- **Live Invoice Preview Ergonomics**:
  - `pane_grid` supports resizable split panes ([docs.rs/iced pane_grid](https://docs.rs/iced/latest/iced/widget/fn.pane_grid.html)).
  - `image::Handle::from_rgba(width, height, Bytes)` and `svg::Handle` support in-memory raster/vector rendering ([docs.rs/iced image::Handle](https://docs.rs/iced/latest/iced/widget/image/enum.Handle.html), [docs.rs/iced Svg](https://docs.rs/iced/latest/iced/widget/svg/struct.Svg.html)), and `canvas::Canvas` supports custom 2D drawing ([docs.rs/iced Canvas](https://docs.rs/iced/latest/iced/widget/canvas/struct.Canvas.html)).
  - However, there is **no built-in zoom/pan viewport** equivalent to `egui::Scene`; smooth wheel-zoom and drag-pan must be implemented manually via `canvas::Program` or custom mouse-event handling.
- **Forms, Tables & Layout Controls**:
  - Ships `text_input`, `slider`, `pick_list`, `checkbox`, `toggler`, `scrollable`, and a new `table` widget ([docs.rs/iced Table](https://docs.rs/iced/latest/iced/widget/table/struct.Table.html)).
  - **Gaps for `erechnung`**: `table` is a basic grid without built-in row virtualization, column resizing, or sorting; no built-in color picker, date picker, or drag-scrub numeric input (requires community crates like `iced_aw` or custom widgets).
  - For a settings-heavy app with dozens of layout sliders, color fields, and dynamic multi-line-item rows, TEA message enums (`Message::SetMarginTop(f32)`, `Message::LineItemQtyChanged(usize, String)`, etc.) add significant ceremony compared to immediate mode.
- **Cross-Platform & Accessibility**:
  - Ships both `wgpu` GPU rendering and `tiny-skia` pure-Rust CPU software fallback — an advantage on GPU-less Windows machines/VMs.
  - **Accessibility gap**: Platform screen-reader / AccessKit support remains open and unmerged as of Dec 2026 ([iced-rs/iced#552](https://github.com/iced-rs/iced/issues/552), Draft PR [#1849](https://github.com/iced-rs/iced/pull/1849), PR [#3577](https://github.com/iced-rs/iced/pull/3577)).
- **Verdict**: Strongest pure-Rust runner-up if the team strongly prefers Elm-style unidirectional state management and is willing to write custom zoom/pan, color picker, and virtualized ledger table widgets.

---

### 4.3 `slint` (`1.19.1`, Triple-Licensed)

- **Architecture & Maturity**: Declarative `.slint` UI DSL compiled to Rust at build time via `slint-build` (or proc-macro), with a mature `1.x` semver-stable API (`1.19.1`, Nov 2026) and strong commercial backing by SixtyFPS GmbH ([crates.io/slint](https://crates.io/crates/slint)).
- **Licensing (Key Blocker for Permissive Requirement)**:
  - Slint is **not** MIT or Apache-2.0 licensed ([slint LICENSE.md](https://github.com/slint-ui/slint/blob/master/LICENSE.md)). You must choose one of:
    1. **`GPL-3.0-only`**: Free for open-source apps, but imposes GPLv3 copyleft on the distributed combined binary ([slint FAQ.md](https://github.com/slint-ui/slint/blob/master/FAQ.md)).
    2. **`LicenseRef-Slint-Royalty-free-2.0`**: Free for desktop/mobile/web apps (including proprietary), **non-OSI license** requiring you to display either the `AboutSlint` widget in an accessible About dialog / splash screen or the Slint attribution badge on the public download webpage ([LicenseRef-Slint-Royalty-free-2.0.md](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)).
    3. **Commercial license**: Paid subscription removing attribution/embedded restrictions.
- **Live Invoice Preview & Controls**:
  - `SharedPixelBuffer<Rgba8Pixel>` + `Image::from_rgba8(...)` provides zero-copy-friendly CPU raster uploads (documented with `tiny-skia` examples) ([docs.slint.dev Image](https://docs.slint.dev/latest/docs/rust/slint/struct.Image)).
  - **No built-in `Canvas` widget** ([slint-ui/slint#5714](https://github.com/slint-ui/slint/discussions/5714)); interactive zoom/pan preview must be wired through `TouchArea`/pointer events in `.slint` forwarding transforms to Rust.
  - Native-looking styles (`fluent` on Windows, `cupertino` on macOS, `material`/`cosmic` on Linux), `StandardTableView`, and built-in AccessKit accessibility are major strengths.
  - Renderers via `winit` backend include pure-Rust `femtovg` (OpenGL), `femtovg-wgpu` (DX12/Vulkan/Metal), `software` (CPU fallback), and optional C++ `skia` ([docs.slint.dev Winit Backend](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/)).
- **Verdict**: Best choice if OS-native look-and-feel and `1.x` stability outweigh licensing constraints and `.slint` DSL/Rust model-bridging boilerplate. For `erechnung`, the non-permissive license and DSL boundary friction make `egui`/`eframe` a better fit.

---

### 4.4 `gpui` + `gpui_platform` (+ `gpui-kit` / `gpui-component`) (`0.3.0` / `1.2.0`, `Apache-2.0`)

- **Architecture & Status**: GPU-accelerated Rust UI framework from Zed Industries (`Apache-2.0`), running natively on macOS (Metal), Windows (Direct3D 11 + DirectWrite), and Linux/FreeBSD (Vulkan/OpenGL via `wgpu` on Wayland/X11) at 120 FPS ([zed-industries/gpui](https://github.com/zed-industries/gpui/), [gpui.rs docs](https://gpui.rs/docs/)).
- **Component Ecosystem**: Bare `gpui` is low-level (flexbox `div()` styling, layout, text, images) and ships **almost no standard desktop form widgets**. Building an invoicing app requires pairing it with a third-party widget library such as Longbridge's **`gpui-kit` / `gpui-component`** (`1.2.0`, `Apache-2.0`, 24.1k stars, 75+ components including `Table`, `Input`, `Slider`, `ColorPicker`, `Resizable` panes, and AccessKit accessibility) ([longbridge/gpui-kit](https://github.com/longbridge/gpui-kit), [gpui-kit docs](https://gpui-kit.com/llms-full.txt)).
- **Why It Is Too Heavy / Volatile for `erechnung` Today**:
  - **Pre-1.0 & No MSRV**: Official README explicitly states: *"GPUI is pre-1.0 and evolves actively alongside Zed and Delta, so releases can include breaking API changes. GPUI makes no guarantees about a minimum supported Rust version (MSRV) and tracks the latest stable release"* ([crates.io/gpui](https://crates.io/crates/gpui)).
  - **Large Dependency Footprint**: `gpui@0.3.0` has **77 direct normal dependencies** (60 required), and `gpui-component@1.2.0` has **86 direct normal dependencies** (40 required) — far heavier compile times and lockfile footprint than `egui`/`eframe` or `iced`.
  - **Windows Build & Runtime Constraints**: Requires MSVC C++ build tools + Windows 10/11 SDK, and `--release` builds invoke the Windows SDK's **`fxc.exe`** shader compiler at build time for Direct3D 11 shaders ([gpui.rs Windows docs](https://gpui.rs/docs/platforms/windows/)). Requires a Direct3D 11 GPU driver with no CPU software renderer fallback.
  - **Version Pinning Coupling**: `gpui-kit` must strictly pin exact `gpui` + `gpui_platform` releases.
- **Verdict**: Compelling for editor-class apps or teams already invested in Zed's stack, but unnecessary build/dependency weight and API churn for a focused invoicing desktop app.

---

## 5. Other Candidates Evaluated & Ruled Out

| Candidate | Latest Version | Downloads (Total / Recent) | Why Ruled Out |
|---|---|---|---|
| **Dioxus (`dioxus` + Blitz)** | `0.7.10` | 4.76M / 1.88M | Default desktop renderer uses a **system WebView** (violates pure-Rust / no-webview constraint). Its pure-Rust WGPU renderer (`dioxus-native` / [Blitz](https://github.com/DioxusLabs/blitz)) is explicitly documented as **experimental / beta** ([Dioxus 0.7 docs](https://dioxuslabs.com/learn/0.7/beyond/project_structure/llms.txt)). |
| **Floem** (`floem`) | `0.3.0` | 50k / 7k | Pure Rust (`MIT`), reactive signals, but tiny adoption and small maintainer pool (primarily Lapce). Does not meet the "industry-standard" bar. |
| **Xilem / Masonry** (`xilem`, `masonry`) | `0.5.0` | 17k / 5.9k (`xilem`) | Pure Rust (`Apache-2.0`), promising Linebender architecture, but early-stage (`0.5.0`, MSRV `1.100`, small ecosystem). |
| **GTK4 / Relm4** (`gtk4`, `relm4`) | `0.11.5` / `0.11.0` | 7.13M / 1.54M | **Not pure Rust** — wraps C GTK4 libraries; heavy Windows DLL bundling and non-native Windows UX (Windows is primary platform). |
| **FLTK** (`fltk`) | `1.5.24` | 1.60M / 95k | **Not pure Rust** — C++ FLTK bindings; dated visual aesthetic and weak high-DPI/modern preview ergonomics. |

---

## 6. Recommended Live Invoice Preview Architecture (Framework-Decoupled)

To guarantee **100% visual parity** between the live desktop preview and the exported DIN 5008 ZUGFeRD PDF/A-3b file, the GUI should **not** re-implement invoice layout using GUI widgets. Instead:

```text
[Settings / Line-Item Edit in egui]
        │  (debounced 30–50 ms while dragging sliders; immediate on commit)
        ▼
[Background Worker Thread (std::thread / channel)]
        │  1. Core renders invoice document (Typst / SVG / PDF bytes)
        │  2. Rasterize visible page(s) to RGBA8 at (base_dpi * zoom * pixels_per_point)
        │     using pure-Rust rasterizer (e.g., resvg/tiny-skia, typst-render, or hayro)
        │  3. Send (page_idx, width, height, Vec<u8>) back to UI + call ctx.request_repaint()
        ▼
[egui UI Thread]
        │  TextureHandle::set(ColorImage::from_rgba_unmultiplied([w, h], &rgba), LINEAR)
        ▼
[CentralPanel Split-Pane Preview]
        • GPU-scaled smooth zoom/pan during active wheel/pinch gestures (60–120 FPS)
        • Crisp re-rasterization triggered once zoom settles (avoids Scene text blur)
        • Page navigation bar (Prev / Next / Fit Width / 100% / Zoom %)
```

### Memory & Performance Sanity Check
- An A4 page at **150 DPI** (100% zoom on 1.5x HiDPI) is `1240 × 1754` RGBA8 = **~8.7 MB**; at **300 DPI** (200% zoom) it is `2480 × 3508` = **~34.8 MB**.
- Re-uploading a single GPU texture via `TextureHandle::set` takes ~1–3 ms on `wgpu`/`glow`, and keeping rasterization off the UI thread guarantees slider dragging stays locked at 60+ FPS with zero stutter.

---

## 7. Concrete Dependency Footprint for `erechnung-gui`

```toml
[dependencies]
egui = "0.38"
eframe = { version = "0.38", default-features = false, features = [
    "accesskit",
    "default_fonts",
    "persistence",
    "system_fonts",
    "wayland",
    "wgpu",
    "x11",
] }
egui_extras = { version = "0.38", features = ["image"] }
rfd = "0.18"
open = "5.4"
```

- **Optional Windows compatibility safety net**: Add `glow` feature to `eframe` if testing reveals older Windows VMs / RDP environments without a working DX12/Vulkan adapter, allowing a runtime fallback from `Renderer::Wgpu` to `Renderer::Glow`.
- **All licenses**: `MIT` or `Apache-2.0` across the entire GUI stack.

---

## 8. Primary Sources

1. **crates.io Registry API** (queried 2026-12-29): `https://crates.io/api/v1/crates/{egui,eframe,egui_extras,iced,slint,gpui,gpui_platform,gpui-component,floem,xilem,masonry,dioxus,gtk4,relm4,fltk,rfd,open,resvg,tiny-skia,hayro}`
2. **egui / eframe**:
   - Repository & README: https://github.com/emilk/egui/blob/main/README.md
   - `eframe` README & `Cargo.toml`: https://github.com/emilk/egui/blob/main/crates/eframe/README.md, https://github.com/emilk/egui/blob/main/crates/eframe/Cargo.toml
   - API docs: [egui](https://docs.rs/egui/latest/egui/), [Panel](https://docs.rs/egui/latest/egui/containers/panel/struct.Panel.html), [Scene](https://docs.rs/egui/latest/egui/containers/struct.Scene.html), [TextureHandle](https://docs.rs/egui/latest/egui/struct.TextureHandle.html), [ThemePreference](https://docs.rs/egui/latest/egui/enum.ThemePreference.html), [color_picker](https://docs.rs/egui/latest/egui/widgets/color_picker/index.html), [egui_extras::TableBuilder](https://docs.rs/egui_extras/latest/egui_extras/struct.TableBuilder.html)
   - Reactive mode & RTL/IME issues: [backend_panel.rs](https://github.com/emilk/egui/blob/master/crates/egui_demo_app/src/backend_panel.rs), [PR #8088](https://github.com/emilk/egui/pull/8088), [Issue #8576](https://github.com/emilk/egui/issues/8576), [Issue #4813](https://github.com/emilk/egui/issues/4813)
3. **iced**:
   - Repository & 0.14.0 release: https://github.com/iced-rs/iced, https://github.com/iced-rs/iced/releases/tag/0.14.0
   - API docs: [Table](https://docs.rs/iced/latest/iced/widget/table/struct.Table.html), [Canvas](https://docs.rs/iced/latest/iced/widget/canvas/struct.Canvas.html), [image::Handle](https://docs.rs/iced/latest/iced/widget/image/enum.Handle.html), [Svg](https://docs.rs/iced/latest/iced/widget/svg/struct.Svg.html), [pane_grid](https://docs.rs/iced/latest/iced/widget/fn.pane_grid.html)
   - Accessibility & 0.15 status: [Issue #552](https://github.com/iced-rs/iced/issues/552), [Draft PR #1849](https://github.com/iced-rs/iced/pull/1849), [0.15 Milestone](https://github.com/iced-rs/iced/milestone/26)
4. **Slint**:
   - Licensing: [LICENSE.md](https://github.com/slint-ui/slint/blob/master/LICENSE.md), [FAQ.md](https://github.com/slint-ui/slint/blob/master/FAQ.md), [LicenseRef-Slint-Royalty-free-2.0.md](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)
   - Docs: [Backends & Renderers](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/), [Winit Backend](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/), [Image & SharedPixelBuffer](https://docs.slint.dev/latest/docs/rust/slint/struct.Image), [Canvas discussion #5714](https://github.com/slint-ui/slint/discussions/5714)
5. **GPUI & GPUI Kit**:
   - GPUI repo & docs: https://github.com/zed-industries/gpui, https://gpui.rs/docs/installation/, https://gpui.rs/docs/platforms/windows/, https://gpui.rs/docs/platforms/linux/
   - GPUI Kit / Component: https://github.com/longbridge/gpui-kit, https://gpui-kit.com/llms-full.txt
6. **Dioxus / Blitz**:
   - [Dioxus 0.7 Project Structure / Renderers](https://dioxuslabs.com/learn/0.7/beyond/project_structure/llms.txt), [DioxusLabs/blitz README](https://github.com/DioxusLabs/blitz/blob/main/README.md)
