//! DIN 5008 invoice rendering. Typst is an implementation detail of this crate.

mod error;
mod layout;
mod view;
mod world;
mod xmp;

use erechnung_core::cii::serialize_cii_xml;
use erechnung_core::domain::{
    BankAccount, Client, Invoice, InvoiceSnapshot, LayoutPreset, SellerProfile,
};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use typst::diag::SourceDiagnostic;
use typst::foundations::Datetime;
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};
use typst_render::RenderOptions;

pub use error::{RenderError, Result};
pub use layout::validate_layout;

/// Upper bound that keeps an A4 page raster below roughly 200 MiB.
const MAX_PIXEL_PER_PT: f32 = 10.0;

/// Everything printed on one invoice.
#[derive(Debug, Clone, Copy)]
pub struct InvoiceDocument<'a> {
    pub invoice: &'a Invoice,
    pub seller: &'a SellerProfile,
    pub bank_account: &'a BankAccount,
    pub client: &'a Client,
    pub layout: &'a LayoutPreset,
}

impl<'a> InvoiceDocument<'a> {
    /// Use the parties and layout frozen when `invoice` was finalized.
    pub fn from_snapshot(invoice: &'a Invoice, snapshot: &'a InvoiceSnapshot) -> Self {
        Self {
            invoice,
            seller: &snapshot.seller,
            bank_account: &snapshot.bank_account,
            client: &snapshot.client,
            layout: &snapshot.layout_preset,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewOptions {
    pub pixel_per_pt: f32,
    /// Outline the DIN 5008 zones. Never part of exported PDFs.
    pub din_overlay: bool,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self {
            pixel_per_pt: 2.0,
            din_overlay: false,
        }
    }
}

/// One rasterized page: 8-bit premultiplied RGBA, row by row from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaPage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Rasterize the invoice layout without producing a PDF. Works for drafts.
pub fn render_preview(doc: &InvoiceDocument<'_>, options: &PreviewOptions) -> Result<Vec<RgbaPage>> {
    check_scale(options.pixel_per_pt)?;
    let document = compile(doc, options.din_overlay, None)?;
    let render_options = RenderOptions {
        pixel_per_pt: f64::from(options.pixel_per_pt).into(),
        render_bleed: false,
    };
    Ok(document
        .pages()
        .iter()
        .map(|page| {
            let pixmap = typst_render::render(page, &render_options);
            RgbaPage {
                width: pixmap.width(),
                height: pixmap.height(),
                data: pixmap.take(),
            }
        })
        .collect())
}

/// Produce the final ZUGFeRD PDF/A-3b with the CII XML embedded.
///
/// The output depends only on `doc`, so exporting the same finalized invoice twice yields
/// identical bytes.
pub fn export_pdfa3b(doc: &InvoiceDocument<'_>) -> Result<Vec<u8>> {
    let mode = doc.invoice.output_mode;
    let (Some(file_name), Some(conformance)) =
        (mode.embedded_xml_filename(), mode.xmp_conformance_level())
    else {
        return Err(RenderError::NoPdfForMode(mode));
    };
    let xml = serialize_cii_xml(doc.invoice, doc.seller, doc.bank_account, doc.client)?;
    let document = compile(doc, false, Some((file_name, xml)))?;

    let options = PdfOptions {
        timestamp: Some(document_timestamp(doc.invoice)?),
        standards: PdfStandards::new(&[PdfStandard::A_3b])
            .map_err(|e| RenderError::Typst(e.message().to_string()))?,
        ..PdfOptions::default()
    };
    let pdf = typst_pdf::pdf(&document, &options).map_err(|e| typst_error(&e))?;
    xmp::inject_factur_x(pdf, file_name, conformance)
}

/// Rasterize an existing PDF, for inspecting an export or viewing a historical invoice.
pub fn render_pdf_bytes(pdf: &[u8], pixel_per_pt: f32) -> Result<Vec<RgbaPage>> {
    check_scale(pixel_per_pt)?;
    let pdf = Pdf::new(pdf.to_vec()).map_err(|e| RenderError::Pdf(format!("{e:?}")))?;
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let render = RenderSettings::default();
    let output = PixmapSettings {
        x_scale: pixel_per_pt,
        y_scale: pixel_per_pt,
        bg_color: WHITE,
    };
    pdf.pages()
        .iter()
        .map(|page| {
            let (width, height) = page.render_dimensions();
            let side = width.max(height) * pixel_per_pt;
            if side > f32::from(u16::MAX) || width.min(height) * pixel_per_pt < 1.0 {
                return Err(RenderError::Pdf(format!("unsupported page size {width}x{height} pt")));
            }
            let pixmap = hayro::render(page, &cache, &interpreter, &render, &output);
            Ok(RgbaPage {
                width: u32::from(pixmap.width()),
                height: u32::from(pixmap.height()),
                data: pixmap.data_as_u8_slice().to_vec(),
            })
        })
        .collect()
}

fn check_scale(pixel_per_pt: f32) -> Result<()> {
    if pixel_per_pt > 0.0 && pixel_per_pt <= MAX_PIXEL_PER_PT {
        Ok(())
    } else {
        Err(RenderError::InvalidScale(pixel_per_pt))
    }
}

fn compile(
    doc: &InvoiceDocument<'_>,
    din_overlay: bool,
    xml: Option<(&str, Vec<u8>)>,
) -> Result<PagedDocument> {
    validate_layout(doc.layout)?;
    let data = view::view_data(doc, din_overlay, xml.as_ref().map(|(name, _)| *name))?;
    let world = world::InvoiceWorld::new(doc.layout, data.to_string().into_bytes(), xml)?;
    let result = typst::compile::<PagedDocument>(&world).output;
    // Live preview compiles on every edit; without eviction the memoization cache only grows.
    typst::comemo::evict(10);
    result.map_err(|e| typst_error(&e))
}

fn typst_error(diagnostics: &[SourceDiagnostic]) -> RenderError {
    let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    RenderError::Typst(messages.join("; "))
}

fn document_timestamp(invoice: &Invoice) -> Result<Timestamp> {
    let time = match &invoice.finalized_at {
        Some(raw) => raw
            .parse::<jiff::Timestamp>()
            .map_err(|e| erechnung_core::CoreError::InvalidDate {
                value: raw.clone(),
                reason: e.to_string(),
            })?
            .to_zoned(jiff::tz::TimeZone::UTC)
            .datetime(),
        None => invoice.issue_date.at(0, 0, 0, 0),
    };
    let unsigned = |value: i8| value.unsigned_abs();
    Datetime::from_ymd_hms(
        i32::from(time.year()),
        unsigned(time.month()),
        unsigned(time.day()),
        unsigned(time.hour()),
        unsigned(time.minute()),
        unsigned(time.second()),
    )
    .map(Timestamp::new_utc)
    .ok_or_else(|| RenderError::Pdf(format!("cannot represent timestamp {time}")))
}
