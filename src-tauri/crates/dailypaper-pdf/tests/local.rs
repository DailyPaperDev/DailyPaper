use std::path::Path;

use dailypaper_pdf::PdfErrorCategory;
use dailypaper_pdf::{is_safe_file_name, resolve_pdf_path, safe_file_name, validate_pdf_header};

#[test]
fn derives_stable_safe_file_names() {
    let first = safe_file_name("paper-1");
    let second = safe_file_name("paper-2");
    assert_eq!(first, safe_file_name("paper-1"));
    assert_ne!(first, second);
    assert_eq!(first.len(), 28);
    assert!(first.ends_with(".pdf"));
    assert!(is_safe_file_name(&first));
    assert!(!is_safe_file_name("../paper.pdf"));
    assert!(!is_safe_file_name("ABCDEF0123456789abcdef01.pdf"));
    assert!(!is_safe_file_name("short.pdf"));
}

#[test]
fn resolves_stored_names_without_path_traversal() {
    let root = Path::new("/data/pdfs");
    let name = safe_file_name("paper-1");
    assert_eq!(resolve_pdf_path(root, &name).unwrap(), root.join(&name));

    for unsafe_name in ["../paper.pdf", "sub/paper.pdf", "paper.pdf", "bad123.pdf"] {
        let error = resolve_pdf_path(root, unsafe_name).unwrap_err();
        assert_eq!(error.category, PdfErrorCategory::Path);
    }
}

#[test]
fn validates_pdf_header_prefix() {
    assert!(validate_pdf_header(b"%PDF-1.7\n..."));
    assert!(!validate_pdf_header(b""));
    assert!(!validate_pdf_header(b"%PD"));
    assert!(!validate_pdf_header(b"not a pdf"));
}
