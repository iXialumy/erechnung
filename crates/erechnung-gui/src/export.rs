//! Invoice finalization, artifact emission (PDF/A-3b or XRechnung XML), and re-export.

use std::path::{Path, PathBuf};

use erechnung_core::cii::serialize_cii_xml_from_snapshot;
use erechnung_core::domain::{Invoice, InvoiceSnapshot, OutputMode};
use erechnung_core::storage::Database;
use erechnung_render::{InvoiceDocument, export_pdfa3b};

use crate::sha256::sha256_hex;

#[derive(Debug, Clone)]
pub struct ExportOutcome {
    pub invoice: Invoice,
    pub snapshot: InvoiceSnapshot,
    pub output_path: PathBuf,
    pub sha256: String,
}

/// Persist a draft invoice, atomically finalize it (allocating its monotonic number and freezing
/// its `InvoiceSnapshot`), render the artifact outside any SQLite write transaction, write it to
/// `output_dir`, and record `output_path` + `sha256` on the invoice row.
pub fn finalize_and_export_draft(
    db: &mut Database,
    draft: &Invoice,
    output_dir: &Path,
) -> Result<ExportOutcome, String> {
    let draft_id = db
        .create_draft_invoice(draft)
        .map_err(|e| format!("Failed to save draft: {e}"))?;
    let (mut finalized, snapshot) = db
        .finalize_invoice(draft_id, None, None)
        .map_err(|e| format!("Finalization failed: {e}"))?;

    let invoice_num = finalized
        .invoice_number
        .clone()
        .unwrap_or_else(|| format!("INV-{}", finalized.id));
    let sanitized: String = invoice_num
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let ext = match finalized.output_mode {
        OutputMode::XRechnungXml => "xml",
        OutputMode::ZugferdEn16931 | OutputMode::ZugferdXRechnung => "pdf",
    };
    let dest = output_dir.join(format!("{sanitized}.{ext}"));

    let sha256 = emit_artifact(&finalized, &snapshot, &dest)?;
    let dest_str = dest.to_string_lossy().to_string();
    db.set_invoice_output(finalized.id, &dest_str, &sha256)
        .map_err(|e| format!("Artifact written to {dest_str}, but failed to update DB: {e}"))?;
    finalized.output_path = Some(dest_str);
    finalized.sha256 = Some(sha256.clone());

    Ok(ExportOutcome {
        invoice: finalized,
        snapshot,
        output_path: dest,
        sha256,
    })
}

/// Deterministically re-export an already finalized invoice from its frozen `InvoiceSnapshot`.
pub fn reexport_finalized_invoice(
    invoice: &Invoice,
    snapshot: &InvoiceSnapshot,
    dest: &Path,
) -> Result<String, String> {
    emit_artifact(invoice, snapshot, dest)
}

fn emit_artifact(
    invoice: &Invoice,
    snapshot: &InvoiceSnapshot,
    dest: &Path,
) -> Result<String, String> {
    let bytes = match invoice.output_mode {
        OutputMode::XRechnungXml => serialize_cii_xml_from_snapshot(invoice, snapshot)
            .map_err(|e| format!("CII XML serialization failed: {e}"))?,
        OutputMode::ZugferdEn16931 | OutputMode::ZugferdXRechnung => {
            let doc = InvoiceDocument::from_snapshot(invoice, snapshot);
            export_pdfa3b(&doc).map_err(|e| format!("PDF/A-3b export failed: {e}"))?
        }
    };

    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed to create output directory {}: {e}",
                parent.display()
            )
        })?;
    }
    std::fs::write(dest, &bytes).map_err(|e| format!("Failed to write {}: {e}", dest.display()))?;
    Ok(sha256_hex(&bytes))
}
