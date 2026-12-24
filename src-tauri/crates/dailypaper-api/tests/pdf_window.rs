use dailypaper_api::{
    PdfWindowView, build_pdf_window_route, clean_pdf_window_title, pdf_window_label,
};

#[test]
fn route_carries_reader_view_state() {
    let route = build_pdf_window_route(
        "pool-abc123",
        &PdfWindowView {
            page: Some(3),
            zoom_percent: Some(150),
            fit_width: Some(false),
            notes_open: Some(true),
            annotation_id: Some("mark01".to_owned()),
            ..PdfWindowView::default()
        },
        Some("Paper title"),
    );
    assert_eq!(
        route,
        "index.html#/pdf-window?pdf=pool-abc123&pdfTitle=Paper+title&pdfPage=3&pdfZoom=150&pdfNotes=1&pdfAnnotation=mark01"
    );
}

#[test]
fn route_prefers_fit_width_and_ignores_invalid_values() {
    let route = build_pdf_window_route(
        "pool-fit",
        &PdfWindowView {
            page: Some(0),
            zoom_percent: Some(900),
            fit_width: Some(true),
            notes_open: Some(false),
            annotation_id: Some("bad id/../x".to_owned()),
            ..PdfWindowView::default()
        },
        None,
    );
    assert_eq!(
        route,
        "index.html#/pdf-window?pdf=pool-fit&pdfFit=1&pdfNotes=0"
    );
}

#[test]
fn route_percent_encodes_paper_id() {
    let route = build_pdf_window_route("pool/a b", &PdfWindowView::default(), None);
    assert_eq!(route, "index.html#/pdf-window?pdf=pool%2Fa+b");
}

#[test]
fn title_is_sanitized_and_truncated() {
    assert_eq!(clean_pdf_window_title(None), "PDF 阅读");
    assert_eq!(clean_pdf_window_title(Some(" \n\t ")), "PDF 阅读");
    assert_eq!(
        clean_pdf_window_title(Some("  A\n\tTitle  ")),
        "A Title · PDF"
    );
    let long = "字".repeat(200);
    let cleaned = clean_pdf_window_title(Some(&long));
    assert_eq!(cleaned.chars().filter(|ch| *ch == '字').count(), 120);
    assert!(cleaned.ends_with(" · PDF"));
}

#[test]
fn labels_are_prefixed_and_unique() {
    let first = pdf_window_label("pool-abc");
    let second = pdf_window_label("pool-abc");
    assert!(first.starts_with("pdf-"));
    assert!(second.starts_with("pdf-"));
    assert_ne!(first, second);
}

#[test]
fn route_carries_valid_anchor_fractions() {
    let route = build_pdf_window_route(
        "pool-anchor",
        &PdfWindowView {
            page: Some(4),
            zoom_percent: Some(125),
            fit_width: Some(false),
            anchor_x: Some(0.25),
            anchor_y: Some(0.5),
            attachment_id: Some("att-library01".to_owned()),
            ..PdfWindowView::default()
        },
        None,
    );
    assert!(route.contains("pdfAnchorX=0.250000"));
    assert!(route.contains("pdfAnchorY=0.500000"));
    assert!(route.contains("pdfAttachment=att-library01"));

    let invalid = build_pdf_window_route(
        "pool-anchor",
        &PdfWindowView {
            anchor_x: Some(f64::NAN),
            anchor_y: Some(0.5),
            ..PdfWindowView::default()
        },
        None,
    );
    assert!(!invalid.contains("pdfAnchor"));
}
