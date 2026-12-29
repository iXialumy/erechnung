//! Temporary bridge for typst/typst#5667: `typst-pdf` cannot write custom XMP properties yet.
//! The Factur-X properties are added through a PDF 1.7 incremental update that replaces only
//! the catalog's `/Metadata` stream and leaves the original bytes untouched.

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Dict, Stream};
use pdf_writer::{Chunk, Ref};
use xmp_writer::{CustomNamespace, Namespace, XmpWriter};

use crate::error::{RenderError, Result};

const FACTUR_X_NS: &str = "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#";
const FACTUR_X_PROPERTIES: [(&str, &str); 4] = [
    ("DocumentFileName", "Name of the embedded XML invoice file"),
    ("DocumentType", "Type of the embedded document"),
    ("Version", "Version of the Factur-X XML schema"),
    ("ConformanceLevel", "Conformance level of the embedded invoice data"),
];
const SCHEMAS_END: &str = "</rdf:Bag></pdfaExtension:schemas>";
const DESCRIPTION_END: &str = "</rdf:Description>";

fn malformed(what: &str) -> RenderError {
    RenderError::Pdf(format!("unexpected typst-pdf output: {what}"))
}

pub(crate) fn inject_factur_x(mut pdf: Vec<u8>, file_name: &str, conformance: &str) -> Result<Vec<u8>> {
    let (metadata_id, xmp) = read_metadata(&pdf)?;
    let xmp = merge_factur_x(&xmp, file_name, conformance)?;

    let previous_xref = last_startxref(&pdf)?;
    let trailer = trailer_entries(&pdf, previous_xref)?;

    pdf.push(b'\n');
    let object_offset = pdf.len();
    let mut chunk = Chunk::new();
    chunk.metadata(metadata_id, xmp.as_bytes());
    pdf.extend_from_slice(chunk.as_bytes());

    let xref_offset = pdf.len();
    let id = metadata_id.get();
    pdf.extend_from_slice(format!("xref\n{id} 1\n{object_offset:010} 00000 n\r\ntrailer\n<<").as_bytes());
    pdf.extend_from_slice(&trailer);
    pdf.extend_from_slice(
        format!("\n  /Prev {previous_xref}\n>>\nstartxref\n{xref_offset}\n%%EOF\n").as_bytes(),
    );
    Ok(pdf)
}

fn read_metadata(pdf: &[u8]) -> Result<(Ref, String)> {
    let parsed = Pdf::new(pdf.to_vec()).map_err(|e| RenderError::Pdf(format!("{e:?}")))?;
    let xref = parsed.xref();
    let catalog: Dict<'_> = xref
        .get(xref.root_id())
        .ok_or_else(|| malformed("no catalog"))?;
    let reference = catalog
        .get_ref("Metadata")
        .filter(|r| r.gen_number == 0)
        .ok_or_else(|| malformed("no /Metadata reference"))?;
    let stream: Stream<'_> = catalog
        .get("Metadata")
        .ok_or_else(|| malformed("no /Metadata stream"))?;
    let xmp = stream
        .decoded()
        .map_err(|e| RenderError::Pdf(format!("{e:?}")))?;
    let xmp = String::from_utf8(xmp.into_owned()).map_err(|_| malformed("XMP is not UTF-8"))?;
    let id = i32::try_from(reference.obj_number).map_err(|_| malformed("object number"))?;
    Ok((Ref::new(id), xmp))
}

fn last_startxref(pdf: &[u8]) -> Result<usize> {
    let position = rfind(pdf, b"startxref").ok_or_else(|| malformed("no startxref"))?;
    std::str::from_utf8(&pdf[position + b"startxref".len()..])
        .ok()
        .and_then(|tail| tail.split_whitespace().next())
        .and_then(|offset| offset.parse().ok())
        .filter(|&offset| pdf[..position].get(offset..).is_some_and(|x| x.starts_with(b"xref")))
        .ok_or_else(|| malformed("no classic cross-reference table"))
}

/// Entries of the previous trailer dictionary, which an incremental update must repeat.
fn trailer_entries(pdf: &[u8], xref: usize) -> Result<Vec<u8>> {
    let section = &pdf[xref..];
    let start = rfind(section, b"trailer").ok_or_else(|| malformed("no trailer"))?;
    let end = rfind(section, b"startxref").ok_or_else(|| malformed("no startxref"))?;
    section[start + b"trailer".len()..end]
        .trim_ascii()
        .strip_prefix(b"<<")
        .and_then(|dict| dict.strip_suffix(b">>"))
        .map(|entries| entries.trim_ascii_end().to_vec())
        .ok_or_else(|| malformed("no trailer dictionary"))
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// Add the Factur-X properties and their PDF/A extension schema to an existing XMP packet.
fn merge_factur_x(xmp: &str, file_name: &str, conformance: &str) -> Result<String> {
    let namespace = CustomNamespace::new("Factur-X", "fx", FACTUR_X_NS);
    let fx = || Namespace::Custom(Box::new(namespace));

    let mut writer = XmpWriter::new();
    {
        let mut schemas = writer.extension_schemas();
        let mut schema = schemas.add_schema();
        schema.namespace(fx());
        let mut properties = schema.properties();
        for (name, description) in FACTUR_X_PROPERTIES {
            properties
                .add_property()
                .name(name)
                .value_type("Text")
                .category(false)
                .description(description);
        }
    }
    let schema_packet = writer.finish(None);
    let schema = between(&schema_packet, "<rdf:Bag>", SCHEMAS_END)?;

    let mut writer = XmpWriter::new();
    writer.element("DocumentType", fx()).value("INVOICE");
    writer.element("DocumentFileName", fx()).value(file_name);
    writer.element("Version", fx()).value("1.0");
    writer.element("ConformanceLevel", fx()).value(conformance);
    let property_packet = writer.finish(None);
    let properties = between(&property_packet, "<rdf:Description", DESCRIPTION_END)?;

    let schemas_end = xmp
        .rfind(SCHEMAS_END)
        .ok_or_else(|| malformed("XMP has no PDF/A extension schemas"))?;
    let rdf_end = xmp
        .rfind("</rdf:RDF>")
        .ok_or_else(|| malformed("XMP has no RDF root"))?;
    Ok(format!(
        "{}{schema}{}<rdf:Description{properties}{DESCRIPTION_END}{}",
        &xmp[..schemas_end],
        &xmp[schemas_end..rdf_end],
        &xmp[rdf_end..],
    ))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str> {
    text.split_once(start)
        .and_then(|(_, rest)| rest.rsplit_once(end))
        .map(|(inner, _)| inner)
        .ok_or_else(|| RenderError::Pdf(format!("xmp-writer output lacks {start}")))
}
