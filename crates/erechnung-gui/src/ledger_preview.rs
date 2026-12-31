//! Historical ledger preview loader: uses `hayro` (`render_pdf_bytes`) when the original PDF at
//! `output_path` exists and falls back to `typst-render` from the stored immutable `InvoiceSnapshot`
//! when the file is missing or for XML-only invoices.

use std::path::PathBuf;

use erechnung_core::domain::{Invoice, InvoiceSnapshot, OutputMode};
use erechnung_render::{InvoiceDocument, PreviewOptions, render_pdf_bytes, render_preview};

use crate::preview::CachedPage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerPreviewSource {
    /// Original finalized PDF read from `output_path` and rasterized with `hayro`.
    OriginalPdfHayro(PathBuf),
    /// Original PDF was missing/unreadable; deterministically re-rendered via `typst-render`
    /// from the frozen `InvoiceSnapshot`.
    SnapshotFallbackTypst { missing_path: Option<String> },
    /// Standalone `XRechnungXml` invoice (no PDF artifact emitted); visual sheet rendered from
    /// the frozen `InvoiceSnapshot` via `typst-render`.
    XmlSnapshotTypst,
}

impl LedgerPreviewSource {
    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::OriginalPdfHayro(_) => "Original PDF (hayro)",
            Self::SnapshotFallbackTypst { .. } => "Snapshot Fallback (typst-render)",
            Self::XmlSnapshotTypst => "XRechnung XML + Snapshot Preview",
        }
    }

    pub fn is_fallback(&self) -> bool {
        matches!(self, Self::SnapshotFallbackTypst { .. })
    }
}

#[derive(Debug, Clone)]
pub struct LedgerPreview {
    pub source: LedgerPreviewSource,
    pub pages: Vec<CachedPage>,
}

/// Load a historical preview for a finalized invoice.
pub fn load_ledger_preview(
    invoice: &Invoice,
    snapshot: &InvoiceSnapshot,
    pixel_per_pt: f32,
) -> Result<LedgerPreview, String> {
    if invoice.output_mode == OutputMode::XRechnungXml {
        let doc = InvoiceDocument::from_snapshot(invoice, snapshot);
        let pages = render_preview(
            &doc,
            &PreviewOptions {
                pixel_per_pt,
                din_overlay: false,
            },
        )
        .map_err(|e| format!("Snapshot render failed: {e}"))?;
        return Ok(LedgerPreview {
            source: LedgerPreviewSource::XmlSnapshotTypst,
            pages: pages.into_iter().map(CachedPage::from_rgba_page).collect(),
        });
    }

    if let Some(path_str) = invoice
        .output_path
        .as_deref()
        .filter(|p| !p.trim().is_empty())
    {
        let path = PathBuf::from(path_str);
        if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
            && let Ok(pages) = render_pdf_bytes(&bytes, pixel_per_pt)
            && !pages.is_empty()
        {
            return Ok(LedgerPreview {
                source: LedgerPreviewSource::OriginalPdfHayro(path),
                pages: pages.into_iter().map(CachedPage::from_rgba_page).collect(),
            });
        }
    }

    let doc = InvoiceDocument::from_snapshot(invoice, snapshot);
    let pages = render_preview(
        &doc,
        &PreviewOptions {
            pixel_per_pt,
            din_overlay: false,
        },
    )
    .map_err(|e| format!("Snapshot fallback render failed: {e}"))?;
    Ok(LedgerPreview {
        source: LedgerPreviewSource::SnapshotFallbackTypst {
            missing_path: invoice.output_path.clone(),
        },
        pages: pages.into_iter().map(CachedPage::from_rgba_page).collect(),
    })
}
