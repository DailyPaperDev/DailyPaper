use std::collections::{BTreeMap, HashMap};

const MAX_JS_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum JsValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsValue>),
    Object(BTreeMap<String, JsValue>),
    Unknown,
}

impl JsValue {
    pub fn as_array(&self) -> Option<&[JsValue]> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&BTreeMap<String, JsValue>> {
        match self {
            Self::Object(values) => Some(values),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsValue> {
        self.as_object()?.get(key)
    }

    pub fn scalar_string(&self) -> Option<String> {
        match self {
            Self::String(value) => Some(value.clone()),
            Self::Number(value) => Some(value.clone()),
            Self::Bool(value) => Some(value.to_string()),
            _ => None,
        }
    }
}

pub(crate) fn parse_js_expression(
    source: &str,
    environment: Option<&HashMap<String, JsValue>>,
) -> JsValue {
    JsParser {
        source,
        position: 0,
        environment,
        depth: 0,
    }
    .parse_value()
}

pub(crate) fn split_top_level_args(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(current) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == current {
                quote = None;
            }
            index += 1;
            continue;
        }
        if matches!(byte, b'"' | b'\'' | b'`') {
            quote = Some(byte);
            index += 1;
            continue;
        }
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            b',' if depth == 0 => {
                push_argument(&mut parts, &source[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    if start <= source.len() {
        push_argument(&mut parts, &source[start..]);
    }
    parts
}

fn push_argument<'a>(parts: &mut Vec<&'a str>, value: &'a str) {
    let value = value.trim();
    if !value.is_empty() {
        parts.push(value);
    }
}

struct JsParser<'a> {
    source: &'a str,
    position: usize,
    environment: Option<&'a HashMap<String, JsValue>>,
    depth: usize,
}

impl<'a> JsParser<'a> {
    fn parse_value(&mut self) -> JsValue {
        if self.depth >= MAX_JS_DEPTH {
            self.advance_char();
            return JsValue::Unknown;
        }
        self.skip_whitespace();
        let Some(ch) = self.peek_char() else {
            return JsValue::Unknown;
        };
        match ch {
            '"' | '\'' => JsValue::String(self.parse_string()),
            '{' => {
                self.depth += 1;
                let value = self.parse_object();
                self.depth -= 1;
                value
            }
            '[' => {
                self.depth += 1;
                let value = self.parse_array();
                self.depth -= 1;
                value
            }
            '-' | '0'..='9' | '.' => JsValue::Number(self.parse_number()),
            'a'..='z' | 'A'..='Z' | '_' | '$' => self.parse_identifier(),
            '(' => {
                self.skip_balanced_parens();
                JsValue::Unknown
            }
            _ => {
                self.advance_char();
                JsValue::Unknown
            }
        }
    }

    fn parse_identifier(&mut self) -> JsValue {
        let start = self.position;
        while self
            .peek_char()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$'))
        {
            self.advance_char();
        }
        let name = &self.source[start..self.position];
        let literal = match name {
            "true" => Some(JsValue::Bool(true)),
            "false" => Some(JsValue::Bool(false)),
            "null" | "undefined" => Some(JsValue::Null),
            _ => None,
        };
        if literal.is_some() {
            return literal.unwrap_or(JsValue::Unknown);
        }
        if let Some(value) = self.environment.and_then(|env| env.get(name)) {
            return value.clone();
        }
        self.skip_whitespace();
        if self.peek_char() == Some('(') {
            self.skip_balanced_parens();
        }
        JsValue::Unknown
    }

    fn parse_number(&mut self) -> String {
        let start = self.position;
        let mut seen_exponent = false;
        if self.peek_char() == Some('-') {
            self.advance_char();
        }
        if self.source[self.position..].starts_with("0x")
            || self.source[self.position..].starts_with("0X")
        {
            self.advance_char();
            self.advance_char();
            while self
                .peek_char()
                .is_some_and(|ch| ch.is_ascii_hexdigit() || ch == '_')
            {
                self.advance_char();
            }
            return self.source[start..self.position].replace('_', "");
        }
        while let Some(ch) = self.peek_char() {
            let allowed = match ch {
                '0'..='9' | '.' | '_' => true,
                '+' | '-' => seen_exponent,
                'e' | 'E' => {
                    seen_exponent = true;
                    true
                }
                _ => false,
            };
            if !allowed {
                break;
            }
            self.advance_char();
        }
        self.source[start..self.position].to_owned()
    }

    fn parse_string(&mut self) -> String {
        let Some(quote) = self.peek_char() else {
            return String::new();
        };
        self.advance_char();
        let mut output = String::new();
        while let Some(ch) = self.peek_char() {
            if ch == quote {
                self.advance_char();
                break;
            }
            if ch != '\\' {
                output.push(ch);
                self.advance_char();
                continue;
            }
            self.advance_char();
            let Some(escaped) = self.peek_char() else {
                break;
            };
            match escaped {
                'n' => {
                    output.push('\n');
                    self.advance_char();
                }
                'r' => {
                    output.push('\r');
                    self.advance_char();
                }
                't' => {
                    output.push('\t');
                    self.advance_char();
                }
                'b' => {
                    output.push('\u{0008}');
                    self.advance_char();
                }
                'f' => {
                    output.push('\u{000c}');
                    self.advance_char();
                }
                'v' => {
                    output.push('\u{000b}');
                    self.advance_char();
                }
                '0' => {
                    output.push('\0');
                    self.advance_char();
                }
                '\\' | '/' | '"' | '\'' => {
                    output.push(escaped);
                    self.advance_char();
                }
                '\n' => {
                    self.advance_char();
                }
                'u' => {
                    self.advance_char();
                    self.parse_unicode_escape(&mut output);
                }
                'x' => {
                    self.advance_char();
                    if let Some(value) = self.read_hex_char(2) {
                        output.push(value);
                    }
                }
                _ => {
                    output.push(escaped);
                    self.advance_char();
                }
            }
        }
        output
    }

    fn parse_unicode_escape(&mut self, output: &mut String) {
        let Some(first) = self.read_hex_code(4) else {
            output.push('\u{fffd}');
            return;
        };
        if (0xD800..=0xDBFF).contains(&first)
            && self.peek_char() == Some('\\')
            && self.source[self.position..].starts_with("\\u")
        {
            let saved = self.position;
            self.advance_char();
            self.advance_char();
            if let Some(second) = self.read_hex_code(4)
                && (0xDC00..=0xDFFF).contains(&second)
            {
                let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                output.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                return;
            }
            self.position = saved;
        }
        output.push(char::from_u32(first).unwrap_or('\u{fffd}'));
    }

    fn read_hex_char(&mut self, digits: usize) -> Option<char> {
        self.read_hex_code(digits).and_then(char::from_u32)
    }

    fn read_hex_code(&mut self, digits: usize) -> Option<u32> {
        let end = self.position.checked_add(digits)?;
        let hex = self.source.get(self.position..end)?;
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        self.position = end;
        u32::from_str_radix(hex, 16).ok()
    }

    fn parse_array(&mut self) -> JsValue {
        let mut values = Vec::new();
        if self.peek_char() == Some('[') {
            self.advance_char();
        }
        loop {
            self.skip_whitespace();
            if self.peek_char().is_none() || self.peek_char() == Some(']') {
                if self.peek_char() == Some(']') {
                    self.advance_char();
                }
                break;
            }
            values.push(self.parse_value());
            self.skip_whitespace();
            if self.peek_char() == Some(',') {
                self.advance_char();
                continue;
            }
            if self.peek_char() == Some(']') {
                self.advance_char();
                break;
            }
            self.recover_expression(&[',', ']']);
        }
        JsValue::Array(values)
    }

    fn parse_object(&mut self) -> JsValue {
        let mut values = BTreeMap::new();
        if self.peek_char() == Some('{') {
            self.advance_char();
        }
        loop {
            self.skip_whitespace();
            if self.peek_char().is_none() || self.peek_char() == Some('}') {
                if self.peek_char() == Some('}') {
                    self.advance_char();
                }
                break;
            }
            if self.source[self.position..].starts_with("...") {
                self.position += 3;
                self.recover_expression(&[',', '}']);
            } else {
                let key = self.parse_object_key();
                if key.is_empty() {
                    self.recover_expression(&[',', '}']);
                } else {
                    self.skip_whitespace();
                    let value = if self.peek_char() == Some(':') {
                        self.advance_char();
                        self.parse_value()
                    } else {
                        self.environment
                            .and_then(|env| env.get(&key))
                            .cloned()
                            .unwrap_or(JsValue::Unknown)
                    };
                    values.insert(key, value);
                }
            }
            self.skip_whitespace();
            if self.peek_char() == Some(',') {
                self.advance_char();
                continue;
            }
            if self.peek_char() == Some('}') {
                self.advance_char();
                break;
            }
            self.recover_expression(&[',', '}']);
        }
        JsValue::Object(values)
    }

    fn parse_object_key(&mut self) -> String {
        self.skip_whitespace();
        let Some(ch) = self.peek_char() else {
            return String::new();
        };
        if matches!(ch, '"' | '\'') {
            return self.parse_string();
        }
        let start = self.position;
        while let Some(current) = self.peek_char() {
            if current.is_ascii_whitespace() || matches!(current, ':' | ',' | '}' | '{' | '[') {
                break;
            }
            self.advance_char();
        }
        self.source[start..self.position].to_owned()
    }

    fn recover_expression(&mut self, stops: &[char]) {
        let mut parens = 0usize;
        let mut brackets = 0usize;
        let mut braces = 0usize;
        let mut quote = None;
        let mut escaped = false;
        while let Some(ch) = self.peek_char() {
            if let Some(current) = quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == current {
                    quote = None;
                }
                self.advance_char();
                continue;
            }
            if matches!(ch, '"' | '\'' | '`') {
                quote = Some(ch);
                self.advance_char();
                continue;
            }
            if parens == 0 && brackets == 0 && braces == 0 && stops.contains(&ch) {
                break;
            }
            match ch {
                '(' => parens += 1,
                ')' => parens = parens.saturating_sub(1),
                '[' => brackets += 1,
                ']' => brackets = brackets.saturating_sub(1),
                '{' => braces += 1,
                '}' => braces = braces.saturating_sub(1),
                _ => {}
            }
            self.advance_char();
        }
    }

    fn skip_balanced_parens(&mut self) {
        if self.peek_char() != Some('(') {
            return;
        }
        self.advance_char();
        let mut depth = 1usize;
        let mut quote = None;
        let mut escaped = false;
        while let Some(ch) = self.peek_char() {
            if let Some(current) = quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == current {
                    quote = None;
                }
                self.advance_char();
                continue;
            }
            if matches!(ch, '"' | '\'' | '`') {
                quote = Some(ch);
                self.advance_char();
                continue;
            }
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 {
                    self.advance_char();
                    break;
                }
            }
            self.advance_char();
        }
    }

    fn skip_whitespace(&mut self) {
        while self.peek_char().is_some_and(char::is_whitespace) {
            self.advance_char();
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    fn advance_char(&mut self) {
        if let Some(ch) = self.peek_char() {
            self.position += ch.len_utf8();
        }
    }
}
