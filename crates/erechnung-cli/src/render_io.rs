use std::path::{Path, PathBuf};

use erechnung_core::cii::serialize_cii_xml;
use erechnung_core::domain::OutputMode;
use erechnung_render::{InvoiceDocument, export_pdfa3b};
use sha2::{Digest, Sha256};

use crate::error::CliResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Auto,
    Pdf,
    Xml,
}

pub struct RenderedArtifact {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub sha256: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn render_artifact(
    doc: &InvoiceDocument<'_>,
    format: ExportFormat,
) -> CliResult<RenderedArtifact> {
    let use_xml = match format {
        ExportFormat::Auto => doc.invoice.output_mode == OutputMode::XRechnungXml,
        ExportFormat::Xml => true,
        ExportFormat::Pdf => false,
    };

    let (bytes, extension) = if use_xml {
        let xml = serialize_cii_xml(doc.invoice, doc.seller, doc.bank_account, doc.client)?;
        (xml, "xml")
    } else {
        let pdf = export_pdfa3b(doc)?;
        (pdf, "pdf")
    };

    let sha256 = sha256_hex(&bytes);
    Ok(RenderedArtifact {
        bytes,
        extension,
        sha256,
    })
}

pub fn default_artifact_path(output_dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let safe_stem: String = stem
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        })
        .collect();
    output_dir.join(format!("{safe_stem}.{extension}"))
}

pub fn write_artifact(path: &Path, bytes: &[u8]) -> CliResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}
