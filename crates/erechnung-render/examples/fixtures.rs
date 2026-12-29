//! Write the six-scenario fixture matrix: `cargo run --example fixtures -- <output-dir>`.
//! Every scenario gets its CII XML; hybrid scenarios also get the PDF/A-3b.

#[allow(dead_code)]
#[path = "../tests/common/mod.rs"]
mod common;

use std::path::PathBuf;

use erechnung_core::cii::serialize_cii_xml;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("usage: fixtures <output-dir>")?);
    std::fs::create_dir_all(&out)?;
    for fixture in common::matrix() {
        let doc = fixture.document();
        let xml = serialize_cii_xml(doc.invoice, doc.seller, doc.bank_account, doc.client)?;
        std::fs::write(out.join(format!("{}.xml", fixture.name)), xml)?;
        if doc.invoice.output_mode.embedded_xml_filename().is_some() {
            let pdf = erechnung_render::export_pdfa3b(&doc)?;
            std::fs::write(out.join(format!("{}.pdf", fixture.name)), pdf)?;
        }
        println!("{}", fixture.name);
    }
    Ok(())
}
