//! Pure text cleanup for titles, abstracts and markup (HTML/JATS-like).

const NAMED_ENTITIES: [(&str, &str); 7] = [
    ("&amp;", "&"),
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&quot;", "\""),
    ("&apos;", "'"),
    ("&#39;", "'"),
    ("&nbsp;", " "),
];

pub fn clean_text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Strip HTML/JATS-like tags and decode common entities while keeping
/// unrecognized angle-bracket text (for example `x<y` or `p<0.05`).
pub fn html_to_text(value: &str) -> String {
    let decoded = decode_entities(value);
    let mut output = String::with_capacity(decoded.len());
    let mut index = 0;
    while index < decoded.len() {
        let rest = &decoded[index..];
        if let Some(after_open) = rest.strip_prefix("<!--") {
            if let Some(end) = after_open.find("-->") {
                index += 4 + end + 3;
                continue;
            }
        }
        if rest.starts_with('<') {
            if let Some(end) = rest.find('>') {
                let inner = &rest[1..end];
                if is_markup_tag(inner) {
                    let name = inner
                        .trim_start_matches('/')
                        .split(|c: char| c.is_whitespace() || c == '/')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if is_block_tag(&name) {
                        output.push(' ');
                    }
                    index += end + 1;
                    continue;
                }
            }
        }
        if let Some(ch) = rest.chars().next() {
            output.push(ch);
            index += ch.len_utf8();
        }
    }
    clean_text(&output)
}

fn decode_entities(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position..];
        if let Some(semicolon) = after.find(';') {
            let entity = &after[..=semicolon];
            if let Some(decoded) = decode_entity(entity) {
                output.push_str(&decoded);
                rest = &after[semicolon + 1..];
                continue;
            }
            if semicolon > 12 {
                output.push('&');
                rest = &after[1..];
                continue;
            }
        }
        output.push('&');
        rest = &after[1..];
    }
    output.push_str(rest);
    output
}

fn decode_entity(entity: &str) -> Option<String> {
    for (name, replacement) in NAMED_ENTITIES {
        if entity == name {
            return Some((*replacement).to_owned());
        }
    }
    if let Some(hex) = entity
        .strip_prefix("&#x")
        .or_else(|| entity.strip_prefix("&#X"))
        .and_then(|body| body.strip_suffix(';'))
    {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    if let Some(decimal) = entity
        .strip_prefix("&#")
        .and_then(|body| body.strip_suffix(';'))
    {
        let code = decimal.parse::<u32>().ok()?;
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    None
}

fn is_markup_tag(inner: &str) -> bool {
    let trimmed = inner.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return false;
    }
    let name = trimmed
        .split(|c: char| c.is_whitespace() || c == '/')
        .next()
        .unwrap_or("");
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '-' | '_' | '.'))
}

fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "abstract"
            | "blockquote"
            | "br"
            | "caption"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "sec"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "ul"
    )
}

#[cfg(test)]
mod tests;
