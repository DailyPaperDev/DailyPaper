use std::collections::BTreeMap;

const MAX_TEXT_SAMPLE_BYTES: usize = 32 * 1024;
const MAX_ENTITY_PASSES: usize = 4;
const MAX_ENTITY_NAME_BYTES: usize = 40;

#[derive(Clone, Debug, Default)]
pub(crate) struct HtmlDocument {
    pub title: Option<String>,
    pub lang: Option<String>,
    pub base_href: Option<String>,
    pub meta: Vec<MetaEntry>,
    pub links: Vec<LinkEntry>,
    pub anchors: Vec<AnchorEntry>,
    pub json_ld: Vec<String>,
    pub nuxt_data_json: Option<String>,
    pub nuxt_payload_script: Option<String>,
    pub has_password_field: bool,
    pub text_sample: String,
}

#[derive(Clone, Debug)]
pub(crate) struct MetaEntry {
    pub key: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub(crate) struct LinkEntry {
    pub rel: String,
    pub href: String,
}

#[derive(Clone, Debug)]
pub(crate) struct AnchorEntry {
    pub href: String,
    pub text: String,
}

pub(crate) fn parse_html(html: &str) -> HtmlDocument {
    let mut document = HtmlDocument::default();
    let mut index = 0;
    let mut active_anchor: Option<(String, String)> = None;
    let mut in_body = false;

    while index < html.len() {
        let Some(relative) = html[index..].find('<') else {
            append_text(
                &html[index..],
                &mut active_anchor,
                in_body,
                &mut document.text_sample,
            );
            break;
        };
        let tag_start = index + relative;
        append_text(
            &html[index..tag_start],
            &mut active_anchor,
            in_body,
            &mut document.text_sample,
        );

        if html[tag_start..].starts_with("<!--") {
            index = html[tag_start + 4..]
                .find("-->")
                .map(|end| tag_start + 4 + end + 3)
                .unwrap_or(html.len());
            continue;
        }
        if html[tag_start..].starts_with("<!") || html[tag_start..].starts_with("<?") {
            index = html[tag_start..]
                .find('>')
                .map(|end| tag_start + end + 1)
                .unwrap_or(html.len());
            continue;
        }
        let Some(tag_end) = find_tag_end(html, tag_start + 1) else {
            break;
        };
        let inner = html[tag_start + 1..tag_end].trim();
        let closing = inner.starts_with('/');
        let self_closing = inner.ends_with('/');
        let content = if closing {
            inner[1..].trim_start()
        } else {
            inner
        };
        let name_len = content
            .bytes()
            .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
            .unwrap_or(content.len());
        let name = content[..name_len].to_ascii_lowercase();
        let attributes = if closing {
            BTreeMap::new()
        } else {
            parse_attributes(&content[name_len..])
        };
        index = tag_end + 1;

        if closing {
            if name == "a" {
                finish_anchor(&mut document.anchors, active_anchor.take());
            } else if name == "body" {
                in_body = false;
            }
            if in_body && is_block_tag(&name) {
                append_text(" ", &mut active_anchor, in_body, &mut document.text_sample);
            }
            continue;
        }

        match name.as_str() {
            "script" => {
                let close = find_ascii_ci(html, b"</script", index);
                let body_end = close.unwrap_or(html.len());
                let body = &html[index..body_end];
                let id = attributes.get("id").map(String::as_str).unwrap_or("");
                let script_type = attributes
                    .get("type")
                    .map(|value| value.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                if script_type == "application/ld+json" {
                    document.json_ld.push(body.to_owned());
                }
                if id.eq_ignore_ascii_case("__NUXT_DATA__") {
                    document.nuxt_data_json = Some(body.to_owned());
                }
                if body.contains("window.__NUXT__=") {
                    document.nuxt_payload_script = Some(body.to_owned());
                }
                index = close
                    .map(|position| skip_to_after_closing_tag(html, position))
                    .unwrap_or(html.len());
            }
            "style" => {
                let close = find_ascii_ci(html, b"</style", index);
                index = close
                    .map(|position| skip_to_after_closing_tag(html, position))
                    .unwrap_or(html.len());
            }
            "title" if !self_closing => {
                let close = find_ascii_ci(html, b"</title", index);
                let body_end = close.unwrap_or(html.len());
                let title = clean_text(&html[index..body_end]);
                if !title.is_empty() {
                    document.title = Some(title);
                }
                index = close
                    .map(|position| skip_to_after_closing_tag(html, position))
                    .unwrap_or(html.len());
            }
            "meta" => {
                let key = attributes
                    .get("name")
                    .or_else(|| attributes.get("property"))
                    .or_else(|| attributes.get("http-equiv"))
                    .or_else(|| attributes.get("itemprop"))
                    .map(|value| value.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let content = attributes
                    .get("content")
                    .map(|value| decode_html_entities(value))
                    .unwrap_or_default();
                if !key.is_empty() && !content.is_empty() {
                    document.meta.push(MetaEntry { key, content });
                }
            }
            "link" => {
                let rel = attributes
                    .get("rel")
                    .map(|value| value.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                if let Some(href) = attributes.get("href") {
                    document.links.push(LinkEntry {
                        rel,
                        href: decode_html_entities(href),
                    });
                }
            }
            "base" => {
                if document.base_href.is_none()
                    && let Some(href) = attributes.get("href")
                {
                    document.base_href = Some(decode_html_entities(href));
                }
            }
            "html" => {
                if let Some(lang) = attributes.get("lang") {
                    let lang = clean_text(lang);
                    if !lang.is_empty() {
                        document.lang = Some(lang);
                    }
                }
            }
            "body" => in_body = true,
            "input" => {
                if attributes
                    .get("type")
                    .is_some_and(|value| value.eq_ignore_ascii_case("password"))
                {
                    document.has_password_field = true;
                }
            }
            "a" if !self_closing => {
                finish_anchor(&mut document.anchors, active_anchor.take());
                if let Some(href) = attributes.get("href") {
                    active_anchor = Some((decode_html_entities(href), String::new()));
                }
            }
            _ => {}
        }

        if in_body && is_block_tag(&name) {
            append_text(" ", &mut active_anchor, in_body, &mut document.text_sample);
        }
    }

    finish_anchor(&mut document.anchors, active_anchor.take());
    document
}

fn append_text(
    text: &str,
    active_anchor: &mut Option<(String, String)>,
    in_body: bool,
    text_sample: &mut String,
) {
    if let Some((_, anchor_text)) = active_anchor.as_mut() {
        append_limited(anchor_text, text, 4096);
    }
    if in_body && !text.is_empty() {
        append_limited(text_sample, text, MAX_TEXT_SAMPLE_BYTES);
    }
}

fn append_limited(target: &mut String, value: &str, limit: usize) {
    if target.len() >= limit || value.is_empty() {
        return;
    }
    let remaining = limit - target.len();
    let mut end = remaining.min(value.len());
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    target.push_str(&value[..end]);
}

fn finish_anchor(anchors: &mut Vec<AnchorEntry>, anchor: Option<(String, String)>) {
    let Some((href, text)) = anchor else {
        return;
    };
    let href = href.trim().to_owned();
    if href.is_empty() {
        return;
    }
    anchors.push(AnchorEntry {
        href,
        text: clean_text(&text),
    });
}

pub(crate) fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(current) = quote {
            if byte == current {
                quote = None;
            }
        } else if matches!(byte, b'"' | b'\'') {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

pub(crate) fn parse_attributes(raw: &str) -> BTreeMap<String, String> {
    let mut attributes = BTreeMap::new();
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len()
            && (bytes[index].is_ascii_whitespace() || matches!(bytes[index], b'/' | b'>'))
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'=' | b'/' | b'>')
        {
            index += 1;
        }
        let name = raw[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && matches!(bytes[index], b'"' | b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = raw[value_start..index].to_owned();
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                {
                    index += 1;
                }
                value = raw[value_start..index].to_owned();
            }
        }
        if !name.is_empty() {
            attributes.insert(name, value);
        }
    }
    attributes
}

fn find_ascii_ci(haystack: &str, needle: &[u8], start: usize) -> Option<usize> {
    let bytes = haystack.as_bytes();
    if needle.is_empty() || start >= bytes.len() || needle.len() > bytes.len() - start {
        return None;
    }
    (start..=bytes.len() - needle.len())
        .find(|&index| bytes[index..index + needle.len()].eq_ignore_ascii_case(needle))
}

fn skip_to_after_closing_tag(html: &str, closing_start: usize) -> usize {
    html[closing_start..]
        .find('>')
        .map(|end| closing_start + end + 1)
        .unwrap_or(html.len())
}

pub(crate) fn clean_text(value: &str) -> String {
    let decoded = decode_html_entities(value);
    let unescaped = decode_unicode_escapes(&decoded);
    let decoded = decode_html_entities(&unescaped);
    finish_text(&strip_markup(&decoded))
}

pub(crate) fn decode_html_entities(value: &str) -> String {
    let mut current = value.to_owned();
    for _ in 0..MAX_ENTITY_PASSES {
        let decoded = decode_html_entities_once(&current);
        if decoded == current {
            break;
        }
        current = decoded;
    }
    current
}

fn decode_html_entities_once(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut index = 0;
    while let Some(relative) = value[index..].find('&') {
        let amp = index + relative;
        output.push_str(&value[index..amp]);
        let remainder = &value[amp + 1..];
        let Some(semicolon) = remainder.find(';') else {
            output.push('&');
            index = amp + 1;
            continue;
        };
        if semicolon <= MAX_ENTITY_NAME_BYTES
            && let Some(decoded) = decode_entity_body(&remainder[..semicolon])
        {
            output.push_str(&decoded);
            index = amp + 1 + semicolon + 1;
            continue;
        }
        output.push('&');
        index = amp + 1;
    }
    output.push_str(&value[index..]);
    output
}

fn decode_entity_body(body: &str) -> Option<String> {
    if body.is_empty()
        || body
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || matches!(byte, b'&' | b'<'))
    {
        return None;
    }
    if let Some(number) = body.strip_prefix('#') {
        let hex = number
            .strip_prefix('x')
            .or_else(|| number.strip_prefix('X'));
        let code = if let Some(hex) = hex {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            number.parse::<u32>().ok()?
        };
        if code == 160 {
            return Some(" ".to_owned());
        }
        return char::from_u32(code).map(|value| value.to_string());
    }
    let decoded = match body {
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        _ => match body.to_ascii_lowercase().as_str() {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
            "rsquo" | "lsquo" | "sbquo" => "'",
            "ldquo" | "rdquo" | "bdquo" | "laquo" | "raquo" => "\"",
            "ndash" => "–",
            "mdash" => "—",
            "hellip" => "…",
            "bull" => "•",
            "middot" => "·",
            "copy" => "©",
            "reg" => "®",
            "trade" => "™",
            "deg" => "°",
            "plusmn" => "±",
            "times" => "×",
            "divide" => "÷",
            "micro" => "µ",
            "alpha" => "α",
            "beta" => "β",
            "gamma" => "γ",
            "delta" => "δ",
            "mu" => "μ",
            "auml" => "ä",
            "ouml" => "ö",
            "uuml" => "ü",
            "szlig" => "ß",
            "eacute" => "é",
            "egrave" => "è",
            "aacute" => "á",
            "iacute" => "í",
            "oacute" => "ó",
            "uacute" => "ú",
            "ntilde" => "ñ",
            "ccedil" => "ç",
            _ => return None,
        },
    };
    Some(decoded.to_owned())
}

fn decode_unicode_escapes(value: &str) -> String {
    if !value.contains('\\') {
        return value.to_owned();
    }
    let mut output = String::with_capacity(value.len());
    let mut index = 0;
    while index < value.len() {
        let Some(ch) = value[index..].chars().next() else {
            break;
        };
        if ch != '\\' {
            output.push(ch);
            index += ch.len_utf8();
            continue;
        }
        let rest = &value[index + 1..];
        let Some(escaped) = rest.chars().next() else {
            output.push('\\');
            break;
        };
        match escaped {
            '\\' => {
                output.push('\\');
                index += 2;
            }
            '/' => {
                output.push('/');
                index += 2;
            }
            '"' => {
                output.push('"');
                index += 2;
            }
            '\'' => {
                output.push('\'');
                index += 2;
            }
            'n' | 'r' | 't'
                if !rest
                    .as_bytes()
                    .get(1)
                    .is_some_and(|byte| byte.is_ascii_alphabetic()) =>
            {
                output.push(' ');
                index += 2;
            }
            'u' => {
                if let Some((decoded, consumed)) = decode_unicode_unit(rest) {
                    output.push(decoded);
                    index += consumed + 1;
                } else {
                    output.push('\\');
                    index += 1;
                }
            }
            'x' => {
                if let Some(hex) = rest.get(1..3)
                    && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                    && let Ok(code) = u8::from_str_radix(hex, 16)
                    && let Some(decoded) = char::from_u32(u32::from(code))
                {
                    output.push(decoded);
                    index += 4;
                } else {
                    output.push('\\');
                    index += 1;
                }
            }
            _ => {
                output.push('\\');
                index += 1;
            }
        }
    }
    output
}

fn decode_unicode_unit(rest: &str) -> Option<(char, usize)> {
    let hex = rest.get(1..5)?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let first = u32::from_str_radix(hex, 16).ok()?;
    if (0xD800..=0xDBFF).contains(&first)
        && rest.as_bytes().get(5) == Some(&b'\\')
        && rest.as_bytes().get(6) == Some(&b'u')
        && let Some(low_hex) = rest.get(7..11)
        && low_hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        let low = u32::from_str_radix(low_hex, 16).ok()?;
        if (0xDC00..=0xDFFF).contains(&low) {
            let code = 0x10000 + ((first - 0xD800) << 10) + (low - 0xDC00);
            return char::from_u32(code).map(|decoded| (decoded, 11));
        }
    }
    char::from_u32(first).map(|decoded| (decoded, 5))
}

fn strip_markup(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut index = 0;
    while index < value.len() {
        let rest = &value[index..];
        if rest.starts_with("<!--")
            && let Some(end) = rest.find("-->")
        {
            index += end + 3;
            continue;
        }
        if rest.starts_with('<')
            && let Some(end) = rest.find('>')
        {
            let inner = &rest[1..end];
            if is_markup_tag(inner) {
                let name = inner
                    .trim()
                    .trim_start_matches('/')
                    .split(|ch: char| ch.is_whitespace() || ch == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let local_name = name.rsplit(':').next().unwrap_or(&name);
                if is_block_tag(local_name) {
                    output.push(' ');
                }
                index += end + 1;
                continue;
            }
        }
        if let Some(ch) = rest.chars().next() {
            output.push(ch);
            index += ch.len_utf8();
        }
    }
    output
}

fn is_markup_tag(inner: &str) -> bool {
    if inner.is_empty() || inner.starts_with(char::is_whitespace) || inner.contains('<') {
        return false;
    }
    let trimmed = inner.trim_end();
    let closing = trimmed.starts_with('/');
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed);
    if body.is_empty() || body.starts_with(char::is_whitespace) {
        return false;
    }
    let name_len = body
        .bytes()
        .take_while(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-' | b'_' | b'.')
        })
        .count();
    if name_len == 0 || !body.as_bytes()[0].is_ascii_alphabetic() {
        return false;
    }
    let remainder = &body[name_len..];
    if closing {
        return remainder.trim().is_empty();
    }
    if remainder.is_empty() {
        return true;
    }
    let remainder = remainder.trim();
    if remainder.is_empty() || remainder == "/" {
        return true;
    }
    let separator = body.as_bytes()[name_len];
    (separator.is_ascii_whitespace() || separator == b'/') && remainder.contains('=')
}

fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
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

fn finish_text(value: &str) -> String {
    let sanitized = value
        .chars()
        .filter(|ch| *ch != '\u{feff}' && (!ch.is_control() || ch.is_whitespace()))
        .collect::<String>();
    let mut words = sanitized.split_whitespace();
    let Some(first) = words.next() else {
        return String::new();
    };
    let mut output = String::with_capacity(sanitized.len());
    output.push_str(first);
    for word in words {
        output.push(' ');
        output.push_str(word);
    }
    output
}
