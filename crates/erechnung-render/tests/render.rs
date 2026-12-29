mod common;

use common::{Fixture, b2b_19, hybrid_xrechnung, line, matrix};
use erechnung_core::cii::serialize_cii_xml;
use erechnung_core::domain::*;
use erechnung_render::*;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, Name, Stream};

const A4_AT_2X: (u32, u32) = (1191, 1684);

fn preview(fixture: &Fixture, din_overlay: bool) -> Vec<RgbaPage> {
    let options = PreviewOptions {
        din_overlay,
        ..PreviewOptions::default()
    };
    render_preview(&fixture.document(), &options).unwrap()
}

/// Whether anything is printed inside a rectangle given in millimetres.
fn has_ink(page: &RgbaPage, x: std::ops::Range<f64>, y: std::ops::Range<f64>) -> bool {
    let px = |mm: f64| (mm * 72.0 / 25.4 * 2.0) as usize;
    (px(y.start)..px(y.end)).any(|row| {
        (px(x.start)..px(x.end)).any(|col| {
            let offset = (row * page.width as usize + col) * 4;
            page.data[offset..offset + 3].iter().any(|&c| c < 200)
        })
    })
}

fn many_lines(count: usize) -> Vec<LineItem> {
    (1..=count)
        .map(|i| line(i, "Beratung", "2", "100.00", TaxCategory::Standard, "19"))
        .collect()
}

#[test]
fn hybrid_exports_embed_xml_and_declare_matching_xmp() {
    for (fixture, file_name, conformance) in [
        (b2b_19(), "factur-x.xml", "EN 16931"),
        (hybrid_xrechnung(), "xrechnung.xml", "XRECHNUNG"),
    ] {
        let doc = fixture.document();
        let bytes = export_pdfa3b(&doc).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7"));

        let pdf = Pdf::new(bytes).unwrap();
        let xref = pdf.xref();
        let catalog: Dict = xref.get(xref.root_id()).unwrap();
        assert!(catalog.contains_key("OutputIntents"));

        let file_spec: Dict = catalog
            .get::<Array>("AF")
            .unwrap()
            .iter::<Dict>()
            .next()
            .unwrap();
        assert_eq!(&*file_spec.get::<Name>("AFRelationship").unwrap(), b"Alternative");
        let embedded: Stream = file_spec.get::<Dict>("EF").unwrap().get("F").unwrap();
        let expected = serialize_cii_xml(doc.invoice, doc.seller, doc.bank_account, doc.client).unwrap();
        assert_eq!(embedded.decoded().unwrap().as_ref(), expected);

        let metadata: Stream = catalog.get("Metadata").unwrap();
        let xmp = String::from_utf8(metadata.decoded().unwrap().into_owned()).unwrap();
        for expected in [
            "<pdfaid:part>3</pdfaid:part>",
            "<pdfaid:conformance>B</pdfaid:conformance>",
            "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#",
            "<fx:DocumentType>INVOICE</fx:DocumentType>",
            "<fx:Version>1.0</fx:Version>",
            &format!("<fx:DocumentFileName>{file_name}</fx:DocumentFileName>"),
            &format!("<fx:ConformanceLevel>{conformance}</fx:ConformanceLevel>"),
        ] {
            assert!(xmp.contains(expected), "missing {expected} in {xmp}");
        }
    }
}

#[test]
fn xmp_is_appended_as_an_incremental_update() {
    let bytes = export_pdfa3b(&b2b_19().document()).unwrap();
    let count = |needle: &[u8]| bytes.windows(needle.len()).filter(|w| *w == needle).count();
    assert_eq!(count(b"%%EOF"), 2);
    assert_eq!(count(b"/Prev "), 1);
}

#[test]
fn export_is_reproducible() {
    let fixture = b2b_19();
    let export = || export_pdfa3b(&fixture.document()).unwrap();
    assert_eq!(export(), export());
}

#[test]
fn whole_matrix_previews_and_standalone_xml_has_no_pdf() {
    for fixture in matrix() {
        assert_eq!(preview(&fixture, false).len(), 1, "{}", fixture.name);
        if fixture.invoice.output_mode == OutputMode::XRechnungXml {
            let error = export_pdfa3b(&fixture.document()).unwrap_err();
            assert!(matches!(error, RenderError::NoPdfForMode(_)));
        }
    }
}

#[test]
fn exported_pdf_rasterizes_like_the_preview() {
    let mut fixture = b2b_19();
    fixture.invoice.line_items = many_lines(60);
    let preview = preview(&fixture, false);
    let exported = render_pdf_bytes(&export_pdfa3b(&fixture.document()).unwrap(), 2.0).unwrap();

    assert!(preview.len() > 1);
    assert_eq!(preview.len(), exported.len());
    for (preview, exported) in preview.iter().zip(&exported) {
        assert_eq!((preview.width, preview.height), A4_AT_2X);
        assert_eq!(preview.data.len(), (A4_AT_2X.0 * A4_AT_2X.1 * 4) as usize);
        // hayro truncates the fractional A4 width where typst-render rounds it.
        assert!(preview.width.abs_diff(exported.width) <= 1);
        assert!(preview.height.abs_diff(exported.height) <= 1);
        assert!(has_ink(exported, 25.0..190.0, 20.0..200.0));
    }
}

#[test]
fn table_header_repeats_on_following_pages() {
    let mut fixture = b2b_19();
    fixture.invoice.line_items = many_lines(90);
    let accent = [0x1F, 0x4E, 0x79, 0xFF];
    let pages = preview(&fixture, false);
    // The last page may hold only the totals, which are kept together.
    for page in &pages[..pages.len() - 1] {
        let filled = page.data.as_chunks::<4>().0.iter().filter(|p| **p == accent).count();
        assert!(filled > 5_000, "no header bar, only {filled} accent pixels");
    }
}

#[test]
fn letter_form_moves_the_address_window() {
    let mut fixture = b2b_19();
    let recipient_a = (25.0..105.0, 44.7..57.0);
    let recipient_b = (25.0..105.0, 62.7..75.0);

    fixture.layout.letter_form = LetterForm::B;
    let form_b = &preview(&fixture, false)[0];
    assert!(!has_ink(form_b, recipient_a.0.clone(), recipient_a.1.clone()));
    assert!(has_ink(form_b, recipient_b.0, recipient_b.1));

    fixture.layout.letter_form = LetterForm::A;
    assert!(has_ink(&preview(&fixture, false)[0], recipient_a.0, recipient_a.1));
}

#[test]
fn margins_never_move_the_address_window() {
    let mut fixture = b2b_19();
    let window = |page: &RgbaPage| {
        let row = page.width as usize * 4;
        let (top, bottom) = (255 * row, 510 * row);
        page.data[top..bottom]
            .chunks_exact(row)
            .flat_map(|r| r[113 * 4..595 * 4].to_vec())
            .collect::<Vec<_>>()
    };
    let before = window(&preview(&fixture, false)[0]);
    fixture.layout.margin_left_mm = 30.into();
    fixture.layout.margin_top_mm = 10.into();
    assert!(before == window(&preview(&fixture, false)[0]));
}

#[test]
fn overlay_and_fold_marks_are_optional() {
    let mut fixture = b2b_19();
    let plain = preview(&fixture, false);
    assert_ne!(plain, preview(&fixture, true));

    let mark = (5.0..9.0, 104.0..106.0);
    assert!(has_ink(&plain[0], mark.0.clone(), mark.1.clone()));
    fixture.layout.show_fold_marks = false;
    assert!(!has_ink(&preview(&fixture, false)[0], mark.0, mark.1));
}

#[test]
fn draft_without_number_previews_but_does_not_export() {
    let mut fixture = b2b_19();
    fixture.invoice.invoice_number = None;
    assert_eq!(preview(&fixture, false).len(), 1);
    assert!(matches!(
        export_pdfa3b(&fixture.document()),
        Err(RenderError::Core(_))
    ));
}

#[test]
fn invoice_text_is_never_interpreted_as_markup() {
    let mut fixture = b2b_19();
    fixture.invoice.line_items[0].name = "#panic(\"x\") *fett* $x$ <label> @ref \\ [".to_string();
    assert_eq!(preview(&fixture, false).len(), 1);
}

#[test]
fn oversized_recipient_is_rejected_instead_of_leaving_the_window() {
    let mut fixture = b2b_19();
    fixture.client.name = "Gesellschaft für lange Namen ".repeat(12);
    let error = render_preview(&fixture.document(), &PreviewOptions::default()).unwrap_err();
    assert!(error.to_string().contains("Empfängeranschrift"), "{error}");
}

#[test]
fn logo_and_user_font_are_loaded_from_the_preset() {
    let dir = tempfile::tempdir().unwrap();
    let logo = dir.path().join("logo.svg");
    std::fs::write(
        &logo,
        "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20'/></svg>",
    )
    .unwrap();
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/LiberationSans-Regular.ttf");

    let mut fixture = b2b_19();
    fixture.layout.logo_path = Some(logo.to_string_lossy().into_owned());
    fixture.layout.font_regular_path = Some(font.to_string());
    assert!(has_ink(&preview(&fixture, false)[0], 172.0..188.0, 8.0..20.0));
    export_pdfa3b(&fixture.document()).unwrap();

    fixture.layout.logo_path = Some("/does/not/exist.png".to_string());
    assert!(matches!(
        render_preview(&fixture.document(), &PreviewOptions::default()),
        Err(RenderError::Asset { kind: "logo", .. })
    ));
}

#[test]
fn out_of_bounds_layouts_are_rejected() {
    let reject = |change: fn(&mut LayoutPreset)| {
        let mut preset = LayoutPreset::default();
        change(&mut preset);
        assert!(validate_layout(&preset).is_err(), "{preset:?}");
    };
    assert!(validate_layout(&LayoutPreset::default()).is_ok());
    reject(|p| p.font_size_pt = "8.4".parse().unwrap());
    reject(|p| p.font_size_pt = "11.1".parse().unwrap());
    reject(|p| p.margin_left_mm = 5.into());
    reject(|p| p.col_total_pct = 40);
    reject(|p| p.accent_color_hex = "red".to_string());
    reject(|p| p.logo_path = Some("logo.gif".to_string()));
    reject(|p| {
        p.letter_form = LetterForm::A;
        p.logo_max_height_mm = 21.into();
    });

    let mut fixture = b2b_19();
    fixture.layout.font_family = "Unbekannt".to_string();
    assert!(matches!(
        render_preview(&fixture.document(), &PreviewOptions::default()),
        Err(RenderError::InvalidLayout { field: "font_family", .. })
    ));
}

#[test]
fn invalid_pdf_and_scale_are_errors() {
    assert!(matches!(render_pdf_bytes(b"not a pdf", 1.0), Err(RenderError::Pdf(_))));
    assert!(matches!(render_pdf_bytes(b"", f32::NAN), Err(RenderError::InvalidScale(_))));
}
