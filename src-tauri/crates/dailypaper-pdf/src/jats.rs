//! Extract readable body text from Europe PMC JATS XML full text.

const BLOCK_TAGS: [&str; 9] = [
    "p",
    "title",
    "subtitle",
    "caption",
    "label",
    "list-item",
    "disp-quote",
    "speech",
    "td",
];

fn node_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut raw = String::new();
    for descendant in node.descendants() {
        if descendant.is_text()
            && let Some(text) = descendant.text()
        {
            raw.push_str(text);
        }
    }
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn walk_blocks(node: roxmltree::Node<'_, '_>, chunks: &mut Vec<String>) {
    if node.is_element() && BLOCK_TAGS.contains(&node.tag_name().name()) {
        let text = node_text(node);
        if !text.is_empty() {
            chunks.push(text);
        }
        return;
    }
    for child in node.children() {
        if child.is_element() {
            walk_blocks(child, chunks);
        }
    }
}

/// Extract paragraphs, headings, captions and table cells from the `<body>` of
/// JATS XML. Abstract, reference list and back matter are deliberately ignored.
pub fn extract_jats_text(xml: &str) -> String {
    let Ok(document) = roxmltree::Document::parse(xml) else {
        return String::new();
    };
    let Some(body) = document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "body")
    else {
        return String::new();
    };
    let mut chunks = Vec::new();
    walk_blocks(body, &mut chunks);
    if chunks.is_empty() {
        return node_text(body);
    }
    chunks.join("\n").trim().to_owned()
}
