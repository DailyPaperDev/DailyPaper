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

#[test]
fn decodes_backslash_and_unicode_escapes() {
    assert_eq!(
        clean_text(r#"Line 1\nLine 2\r\nLine 3\tEnd \"quoted\" \/path \\folder"#),
        r#"Line 1 Line 2 Line 3 End "quoted" /path \folder"#
    );
    assert_eq!(
        clean_text(r#"A \u0026 B \u03b1 \x7e \u{1F600} \uD83D\uDE00"#),
        "A & B α ~ 😀 😀"
    );
    assert_eq!(
        clean_text(r#"keep invalid \u12 and \unknown escapes"#),
        r#"keep invalid \u12 and \unknown escapes"#
    );
}

#[test]
fn preserves_latex_commands_that_resemble_escapes() {
    let formula =
        r#"$\alpha + \beta + \nabla f + \frac{1}{2} + \theta + \rho + \tau + \nu + \neq + \times$"#;
    assert_eq!(clean_text(formula), formula);
}

#[test]
fn strips_escaped_markup_and_preserves_math_comparisons() {
    assert_eq!(
        html_to_text(
            r#"\u003cp\u003eHello \u003cjats:italic\u003eworld\u003c/jats:italic\u003e\u003c/p\u003e"#
        ),
        "Hello world"
    );
    assert_eq!(
        html_to_text("x < y and z > w; p < 0.05; <b>bold</b> <p>next</p>"),
        "x < y and z > w; p < 0.05; bold next"
    );
    assert_eq!(
        html_to_text("<jats:p>One</jats:p><jats:p>Two</jats:p>"),
        "One Two"
    );
}

#[test]
fn decodes_multiple_entity_layers_and_common_named_entities() {
    assert_eq!(
        html_to_text("&amp;lt;p&amp;gt;A &amp;amp; B &amp;lt;/p&amp;gt;"),
        "A & B"
    );
    assert_eq!(
        html_to_text("2 &times; 3 &le; 9 &ne; 8 &mdash; &alpha; &rsquo; &eacute;"),
        "2 × 3 ≤ 9 ≠ 8 — α ’ é"
    );
    assert_eq!(
        html_to_text("keep AT&T and &unknown; intact"),
        "keep AT&T and &unknown; intact"
    );
    assert_eq!(html_to_text("&#65;&#x42;&#X43;"), "ABC");
}

#[test]
fn decodes_string_escapes_inside_metadata_text() {
    assert_eq!(
        html_to_text(r#"One\nTwo\tThree \"quoted\" &amp; &rsquo;ok&rsquo;"#),
        "One Two Three \"quoted\" & ’ok’"
    );
}
