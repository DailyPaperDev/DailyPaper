use dailypaper_collector::{clean_text, html_to_text};

#[test]
fn collapses_whitespace_and_trims() {
    assert_eq!(clean_text("  a \n\t b   c  "), "a b c");
    assert_eq!(clean_text("\u{00a0}"), "");
}

#[test]
fn strips_markup_and_decodes_entities_with_block_boundaries() {
    assert_eq!(
        html_to_text("<p>Hello <i>world</i> &amp; friends</p><p>Second</p>"),
        "Hello world & friends Second"
    );
    assert_eq!(
        html_to_text("x<y and p<0.05; A&#65;&#x42;&nbsp;end"),
        "x<y and p<0.05; AAB end"
    );
    assert_eq!(
        html_to_text("<!-- comment --><abstract>Text</abstract>"),
        "Text"
    );
    assert_eq!(
        html_to_text("<disp-formula>x<y</disp-formula> tail"),
        "x<y tail"
    );
}
