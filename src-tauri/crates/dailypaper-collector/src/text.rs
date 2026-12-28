//! Pure text cleanup for titles, abstracts and markup (HTML/JATS-like).

const MAX_DECODE_PASSES: usize = 4;
const MAX_ENTITY_LENGTH: usize = 40;

/// Decode escaped backslashes, Unicode escapes and HTML/XML entities and
/// collapse whitespace. Markup tags are preserved; use [`html_to_text`] for
/// human-readable metadata that may contain HTML/JATS markup.
pub fn clean_text(value: &str) -> String {
    finish_text(&decode_layers(value))
}

/// Decode escaped text, strip HTML/JATS-like tags and collapse whitespace while
/// keeping unrecognized angle-bracket text (for example `x < y` or `p < 0.05`).
pub fn html_to_text(value: &str) -> String {
    let decoded = decode_layers(value);
    let mut output = String::with_capacity(decoded.len());
    let mut index = 0;
    while index < decoded.len() {
        let rest = &decoded[index..];
        if let Some(after_open) = rest.strip_prefix("<!--")
            && let Some(end) = after_open.find("-->")
        {
            index += 4 + end + 3;
            continue;
        }
        if rest.starts_with('<')
            && let Some(end) = rest.find('>')
        {
            let inner = &rest[1..end];
            if is_markup_tag(inner) {
                let name = inner
                    .trim_end()
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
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
    finish_text(&output)
}

fn finish_text(value: &str) -> String {
    let sanitized = value
        .chars()
        .filter(|ch| *ch != '\u{feff}' && (!ch.is_control() || ch.is_whitespace()))
        .collect::<String>();
    collapse_whitespace(&sanitized)
}

fn collapse_whitespace(value: &str) -> String {
    let mut words = value.split_whitespace();
    let Some(first) = words.next() else {
        return String::new();
    };
    let mut output = String::with_capacity(value.len());
    output.push_str(first);
    for word in words {
        output.push(' ');
        output.push_str(word);
    }
    output
}

fn decode_layers(value: &str) -> String {
    let decoded_entities = decode_entities(value);
    let unescaped = decode_backslash_escapes(&decoded_entities);
    decode_entities(&unescaped)
}

fn decode_entities(value: &str) -> String {
    let mut current = value.to_owned();
    for _ in 0..MAX_DECODE_PASSES {
        let decoded = decode_entities_once(&current);
        if decoded == current {
            break;
        }
        current = decoded;
    }
    current
}

fn decode_backslash_escapes(value: &str) -> String {
    if !value.contains('\\') {
        return value.to_owned();
    }
    let bytes = value.as_bytes();
    let mut output = String::with_capacity(value.len());
    let mut index = 0;
    while index < bytes.len() {
        let Some(ch) = value[index..].chars().next() else {
            break;
        };
        if ch != '\\' {
            output.push(ch);
            index += ch.len_utf8();
            continue;
        }
        let rest = &value[index + 1..];
        let Some(&escaped) = rest.as_bytes().first() else {
            output.push('\\');
            break;
        };
        match escaped {
            b'\\' => {
                output.push('\\');
                index += 2;
            }
            b'"' => {
                output.push('"');
                index += 2;
            }
            b'\'' => {
                output.push('\'');
                index += 2;
            }
            b'/' => {
                output.push('/');
                index += 2;
            }
            b'n' | b'r' | b't' | b'b' | b'f' if !is_latex_command(rest) => {
                if escaped != b'b' {
                    output.push(' ');
                }
                index += 2;
            }
            b'u' => {
                if let Some((decoded, consumed)) = decode_unicode_escape(&rest[1..]) {
                    output.push(decoded);
                    index += 2 + consumed;
                } else {
                    output.push('\\');
                    index += 1;
                }
            }
            b'x' => {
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

fn is_latex_command(after_backslash: &str) -> bool {
    let length = after_backslash
        .bytes()
        .take_while(|byte| byte.is_ascii_alphabetic())
        .count();
    if length <= 1 {
        return false;
    }
    let name = &after_backslash[..length];
    matches!(
        name,
        "bar"
            | "backslash"
            | "because"
            | "begin"
            | "beta"
            | "between"
            | "bf"
            | "big"
            | "bigg"
            | "biggl"
            | "biggr"
            | "bigl"
            | "bigr"
            | "binom"
            | "bmatrix"
            | "bmod"
            | "boldsymbol"
            | "bullet"
            | "fallingdotseq"
            | "fbox"
            | "fill"
            | "fin"
            | "flat"
            | "floor"
            | "fnsymbol"
            | "font"
            | "footnote"
            | "footnotesize"
            | "forall"
            | "frac"
            | "frown"
            | "frownie"
            | "nabla"
            | "natural"
            | "ne"
            | "nearrow"
            | "neg"
            | "negthinspace"
            | "neq"
            | "newcommand"
            | "newenvironment"
            | "newline"
            | "newpage"
            | "ngeq"
            | "ni"
            | "nleftarrow"
            | "nLeftarrow"
            | "nleftrightarrow"
            | "nLeftrightarrow"
            | "nleq"
            | "nless"
            | "nmid"
            | "nobreak"
            | "nobreakspace"
            | "nocite"
            | "node"
            | "noindent"
            | "nolinebreak"
            | "nolimits"
            | "nonumber"
            | "norm"
            | "normal"
            | "not"
            | "notag"
            | "notin"
            | "nowrap"
            | "nparallel"
            | "nprec"
            | "nrightarrow"
            | "nRightarrow"
            | "nsim"
            | "nsubseteq"
            | "nsupseteq"
            | "nu"
            | "numberwithin"
            | "nwarrow"
            | "raisebox"
            | "raggedleft"
            | "raggedright"
            | "rangle"
            | "rbrace"
            | "rbrack"
            | "rceil"
            | "real"
            | "ref"
            | "renewcommand"
            | "restriction"
            | "rfloor"
            | "rgroup"
            | "rho"
            | "right"
            | "rightarrow"
            | "rightharpoondown"
            | "rightharpoonup"
            | "rightleftarrows"
            | "rightleftharpoons"
            | "rightrightarrows"
            | "rightsquigarrow"
            | "rm"
            | "rmoustache"
            | "roman"
            | "root"
            | "rotatebox"
            | "rule"
            | "tabcolsep"
            | "tag"
            | "tan"
            | "tanh"
            | "tau"
            | "tbinom"
            | "text"
            | "textbf"
            | "textcolor"
            | "textit"
            | "textnormal"
            | "textrm"
            | "textsf"
            | "textstyle"
            | "textsubscript"
            | "textsuperscript"
            | "texttt"
            | "tfrac"
            | "thanks"
            | "theorem"
            | "therefore"
            | "theta"
            | "thickapprox"
            | "thickmuskip"
            | "thinspace"
            | "tilde"
            | "times"
            | "tiny"
            | "title"
            | "to"
            | "today"
            | "top"
            | "topsep"
            | "total"
            | "trace"
            | "triangle"
            | "triangledown"
            | "triangleleft"
            | "trianglelefteq"
            | "triangleq"
            | "triangleright"
            | "trianglerighteq"
            | "tt"
            | "ttfamily"
            | "twocolumn"
            | "twoheadleftarrow"
            | "twoheadrightarrow"
    )
}

fn decode_unicode_escape(after_u: &str) -> Option<(char, usize)> {
    if let Some(rest) = after_u.strip_prefix('{') {
        let end = rest.find('}')?;
        if end == 0 || end > 6 {
            return None;
        }
        let hex = &rest[..end];
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(hex, 16).ok()?;
        return Some((char::from_u32(code)?, end + 2));
    }
    let hex = after_u.get(..4)?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let code = u32::from_str_radix(hex, 16).ok()?;
    if (0xD800..=0xDBFF).contains(&code) {
        let low_escape = after_u.get(4..)?.strip_prefix("\\u")?;
        let low_hex = low_escape.get(..4)?;
        if !low_hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let low = u32::from_str_radix(low_hex, 16).ok()?;
        if !(0xDC00..=0xDFFF).contains(&low) {
            return None;
        }
        let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
        return Some((char::from_u32(combined)?, 10));
    }
    Some((char::from_u32(code)?, 4))
}

fn decode_entities_once(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position..];
        let semicolon = after[1..]
            .bytes()
            .take(MAX_ENTITY_LENGTH)
            .position(|byte| byte == b';')
            .map(|offset| offset + 1);
        if let Some(semicolon) = semicolon {
            let entity = &after[..=semicolon];
            if let Some(decoded) = decode_entity(entity) {
                output.push_str(&decoded);
                rest = &after[semicolon + 1..];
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
    let body = entity.strip_prefix('&')?.strip_suffix(';')?;
    if body.is_empty() {
        return None;
    }
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if hex.is_empty() || hex.len() > 8 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    if let Some(decimal) = body.strip_prefix('#') {
        if decimal.is_empty()
            || decimal.len() > 10
            || !decimal.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let code = decimal.parse::<u32>().ok()?;
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    named_entity(body).map(str::to_owned)
}

fn named_entity(name: &str) -> Option<&'static str> {
    match name {
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "quot" => Some("\""),
        "apos" => Some("'"),
        "nbsp" | "ensp" | "emsp" | "thinsp" | "NewLine" | "Tab" => Some(" "),
        "ndash" => Some("–"),
        "mdash" => Some("—"),
        "hellip" => Some("…"),
        "lsquo" => Some("‘"),
        "rsquo" => Some("’"),
        "ldquo" => Some("“"),
        "rdquo" => Some("”"),
        "laquo" => Some("«"),
        "raquo" => Some("»"),
        "bull" => Some("•"),
        "middot" => Some("·"),
        "sect" => Some("§"),
        "para" => Some("¶"),
        "deg" => Some("°"),
        "plusmn" => Some("±"),
        "times" => Some("×"),
        "divide" => Some("÷"),
        "minus" => Some("−"),
        "micro" => Some("µ"),
        "frac12" => Some("½"),
        "frac14" => Some("¼"),
        "frac34" => Some("¾"),
        "sup1" => Some("¹"),
        "sup2" => Some("²"),
        "sup3" => Some("³"),
        "copy" => Some("©"),
        "reg" => Some("®"),
        "trade" => Some("™"),
        "permil" => Some("‰"),
        "prime" => Some("′"),
        "Prime" => Some("″"),
        "dagger" => Some("†"),
        "Dagger" => Some("‡"),
        "euro" => Some("€"),
        "pound" => Some("£"),
        "yen" => Some("¥"),
        "cent" => Some("¢"),
        "curren" => Some("¤"),
        "brvbar" => Some("¦"),
        "uml" => Some("¨"),
        "macr" => Some("¯"),
        "acute" => Some("´"),
        "cedil" => Some("¸"),
        "ordf" => Some("ª"),
        "ordm" => Some("º"),
        "iexcl" => Some("¡"),
        "iquest" => Some("¿"),
        "le" => Some("≤"),
        "ge" => Some("≥"),
        "ne" | "neq" => Some("≠"),
        "approx" | "asymp" => Some("≈"),
        "sim" => Some("∼"),
        "simeq" => Some("≃"),
        "equiv" => Some("≡"),
        "propto" => Some("∝"),
        "infin" => Some("∞"),
        "sum" => Some("∑"),
        "prod" => Some("∏"),
        "radic" => Some("√"),
        "part" => Some("∂"),
        "nabla" => Some("∇"),
        "forall" => Some("∀"),
        "exist" => Some("∃"),
        "empty" => Some("∅"),
        "isin" => Some("∈"),
        "notin" => Some("∉"),
        "ni" => Some("∋"),
        "sub" => Some("⊂"),
        "sup" => Some("⊃"),
        "sube" => Some("⊆"),
        "supe" => Some("⊇"),
        "cap" => Some("∩"),
        "cup" => Some("∪"),
        "and" => Some("∧"),
        "or" => Some("∨"),
        "not" => Some("¬"),
        "perp" => Some("⊥"),
        "parallel" => Some("∥"),
        "angle" => Some("∠"),
        "lang" => Some("⟨"),
        "rang" => Some("⟩"),
        "int" => Some("∫"),
        "there4" => Some("∴"),
        "because" => Some("∵"),
        "cdot" => Some("⋅"),
        "lowast" => Some("∗"),
        "oplus" => Some("⊕"),
        "otimes" => Some("⊗"),
        "aleph" => Some("ℵ"),
        "hbar" => Some("ℏ"),
        "ell" => Some("ℓ"),
        "larr" | "leftarrow" => Some("←"),
        "rarr" | "rightarrow" => Some("→"),
        "uarr" | "uparrow" => Some("↑"),
        "darr" | "downarrow" => Some("↓"),
        "harr" | "leftrightarrow" => Some("↔"),
        "lArr" | "Leftarrow" => Some("⇐"),
        "rArr" | "Rightarrow" => Some("⇒"),
        "uArr" | "Uparrow" => Some("⇑"),
        "dArr" | "Downarrow" => Some("⇓"),
        "hArr" | "Leftrightarrow" => Some("⇔"),
        "mapsto" => Some("↦"),
        "to" => Some("→"),
        "alpha" => Some("α"),
        "beta" => Some("β"),
        "gamma" => Some("γ"),
        "delta" => Some("δ"),
        "epsilon" => Some("ε"),
        "zeta" => Some("ζ"),
        "eta" => Some("η"),
        "theta" => Some("θ"),
        "iota" => Some("ι"),
        "kappa" => Some("κ"),
        "lambda" => Some("λ"),
        "mu" => Some("μ"),
        "nu" => Some("ν"),
        "xi" => Some("ξ"),
        "omicron" => Some("ο"),
        "pi" => Some("π"),
        "rho" => Some("ρ"),
        "sigma" => Some("σ"),
        "sigmaf" => Some("ς"),
        "tau" => Some("τ"),
        "upsilon" => Some("υ"),
        "phi" => Some("φ"),
        "chi" => Some("χ"),
        "psi" => Some("ψ"),
        "omega" => Some("ω"),
        "Alpha" => Some("Α"),
        "Beta" => Some("Β"),
        "Gamma" => Some("Γ"),
        "Delta" => Some("Δ"),
        "Epsilon" => Some("Ε"),
        "Zeta" => Some("Ζ"),
        "Eta" => Some("Η"),
        "Theta" => Some("Θ"),
        "Iota" => Some("Ι"),
        "Kappa" => Some("Κ"),
        "Lambda" => Some("Λ"),
        "Mu" => Some("Μ"),
        "Nu" => Some("Ν"),
        "Xi" => Some("Ξ"),
        "Omicron" => Some("Ο"),
        "Pi" => Some("Π"),
        "Rho" => Some("Ρ"),
        "Sigma" => Some("Σ"),
        "Tau" => Some("Τ"),
        "Upsilon" => Some("Υ"),
        "Phi" => Some("Φ"),
        "Chi" => Some("Χ"),
        "Psi" => Some("Ψ"),
        "Omega" => Some("Ω"),
        "Agrave" => Some("À"),
        "Aacute" => Some("Á"),
        "Acirc" => Some("Â"),
        "Atilde" => Some("Ã"),
        "Auml" => Some("Ä"),
        "Aring" => Some("Å"),
        "AElig" => Some("Æ"),
        "Ccedil" => Some("Ç"),
        "Egrave" => Some("È"),
        "Eacute" => Some("É"),
        "Ecirc" => Some("Ê"),
        "Euml" => Some("Ë"),
        "Igrave" => Some("Ì"),
        "Iacute" => Some("Í"),
        "Icirc" => Some("Î"),
        "Iuml" => Some("Ï"),
        "ETH" => Some("Ð"),
        "Ntilde" => Some("Ñ"),
        "Ograve" => Some("Ò"),
        "Oacute" => Some("Ó"),
        "Ocirc" => Some("Ô"),
        "Otilde" => Some("Õ"),
        "Ouml" => Some("Ö"),
        "Oslash" => Some("Ø"),
        "Ugrave" => Some("Ù"),
        "Uacute" => Some("Ú"),
        "Ucirc" => Some("Û"),
        "Uuml" => Some("Ü"),
        "Yacute" => Some("Ý"),
        "THORN" => Some("Þ"),
        "szlig" => Some("ß"),
        "agrave" => Some("à"),
        "aacute" => Some("á"),
        "acirc" => Some("â"),
        "atilde" => Some("ã"),
        "auml" => Some("ä"),
        "aring" => Some("å"),
        "aelig" => Some("æ"),
        "ccedil" => Some("ç"),
        "egrave" => Some("è"),
        "eacute" => Some("é"),
        "ecirc" => Some("ê"),
        "euml" => Some("ë"),
        "igrave" => Some("ì"),
        "iacute" => Some("í"),
        "icirc" => Some("î"),
        "iuml" => Some("ï"),
        "eth" => Some("ð"),
        "ntilde" => Some("ñ"),
        "ograve" => Some("ò"),
        "oacute" => Some("ó"),
        "ocirc" => Some("ô"),
        "otilde" => Some("õ"),
        "ouml" => Some("ö"),
        "oslash" => Some("ø"),
        "ugrave" => Some("ù"),
        "uacute" => Some("ú"),
        "ucirc" => Some("û"),
        "uuml" => Some("ü"),
        "yacute" => Some("ý"),
        "thorn" => Some("þ"),
        "yuml" => Some("ÿ"),
        "OElig" => Some("Œ"),
        "oelig" => Some("œ"),
        "Scaron" => Some("Š"),
        "scaron" => Some("š"),
        "Yuml" => Some("Ÿ"),
        "fnof" => Some("ƒ"),
        "circ" => Some("ˆ"),
        "tilde" => Some("˜"),
        _ => None,
    }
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
    // Require attribute-like content so prose such as `x<y and z>w` is kept.
    let separator = body.as_bytes()[name_len];
    (separator.is_ascii_whitespace() || separator == b'/') && remainder.contains('=')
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
