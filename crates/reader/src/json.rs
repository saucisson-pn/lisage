//! The hand-written JSON subset of the wire: numbers are i64, texts
//! are String, objects keep their field order. No serde on the wire
//! (ADR-0104): the renderer and the parser live here, deterministic.

use crate::wire::WireError;

/// The JSON subset of the wire: numbers are i64, texts are String,
/// objects keep their field order (the wire pins it).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Json {
    Number(i64),
    Text(String),
    Bool(bool),
    Null,
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The number of a number field.
    pub(crate) fn as_number(&self) -> Result<i64, WireError> {
        match self {
            Json::Number(number) => Ok(*number),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The text of a text field.
    pub(crate) fn as_text(&self) -> Result<&str, WireError> {
        match self {
            Json::Text(text) => Ok(text),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The flag of a boolean field.
    pub(crate) fn as_bool(&self) -> Result<bool, WireError> {
        match self {
            Json::Bool(flag) => Ok(*flag),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The items of an array field.
    pub(crate) fn as_array(&self) -> Result<&[Json], WireError> {
        match self {
            Json::Array(items) => Ok(items),
            _ => Err(WireError::MalformedLine),
        }
    }
}

/// Renders one JSON value, compact and deterministic.
pub(crate) fn render_json(value: &Json) -> String {
    let mut out = String::new();
    write_json(&mut out, value);
    out
}

/// Writes one separator between the items of a container.
fn write_separator(out: &mut String, index: usize) {
    if index > 0 {
        out.push(',');
    }
}

/// Writes one JSON value into the output.
fn write_json(out: &mut String, value: &Json) {
    match value {
        Json::Number(number) => out.push_str(&number.to_string()),
        Json::Text(text) => write_text(out, text),
        Json::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Json::Null => out.push_str("null"),
        Json::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                write_separator(out, index);
                write_json(out, item);
            }
            out.push(']');
        }
        Json::Object(fields) => {
            out.push('{');
            for (index, (key, item)) in fields.iter().enumerate() {
                write_separator(out, index);
                write_text(out, key);
                out.push(':');
                write_json(out, item);
            }
            out.push('}');
        }
    }
}

/// Writes one JSON text with its escapes, without any literal escape
/// character in this source: the escape characters come from their
/// code points.
fn write_text(out: &mut String, text: &str) {
    let quote = char::from_u32(0x22).expect("the quote code point");
    let escape = char::from_u32(0x5C).expect("the escape code point");
    out.push(quote);
    for character in text.chars() {
        let code = character as u32;
        match code {
            0x22 => {
                out.push(escape);
                out.push(quote);
            }
            0x5C => {
                out.push(escape);
                out.push(escape);
            }
            0x0A => {
                out.push(escape);
                out.push('n');
            }
            0x0D => {
                out.push(escape);
                out.push('r');
            }
            0x09 => {
                out.push(escape);
                out.push('t');
            }
            code if code < 0x20 => {
                out.push(escape);
                out.push_str(&format!("u{:04x}", code));
            }
            _ => out.push(character),
        }
    }
    out.push(quote);
}

/// The hand-written recursive parser of the JSON subset.
pub(crate) struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    /// A parser over one line.
    pub(crate) fn new(line: &str) -> Self {
        Parser {
            chars: line.chars().collect(),
            at: 0,
        }
    }

    /// Skips the spaces.
    pub(crate) fn skip_spaces(&mut self) {
        while matches!(self.chars.get(self.at), Some(c) if c.is_whitespace()) {
            self.at += 1;
        }
    }

    /// The next character, if any.
    pub(crate) fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Whether input remains.
    pub(crate) fn has_more(&self) -> bool {
        self.at < self.chars.len()
    }

    /// Eats one expected character.
    fn eat(&mut self, expected: char) -> Result<(), WireError> {
        self.skip_spaces();
        match self.peek() {
            Some(character) if character == expected => {
                self.at += 1;
                Ok(())
            }
            _ => Err(WireError::MalformedLine),
        }
    }

    /// Parses one value.
    pub(crate) fn parse_value(&mut self) -> Result<Json, WireError> {
        self.skip_spaces();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(Json::Text(self.parse_text()?)),
            Some('t') => self.parse_word("true", Json::Bool(true)),
            Some('f') => self.parse_word("false", Json::Bool(false)),
            Some('n') => self.parse_word("null", Json::Null),
            Some(character) if character == '-' || character.is_ascii_digit() => {
                self.parse_number()
            }
            _ => Err(WireError::MalformedLine),
        }
    }

    /// Parses one text, escape by escape.
    fn parse_text(&mut self) -> Result<String, WireError> {
        self.eat('"')?;
        let mut text = String::new();
        loop {
            let character = self.peek().ok_or(WireError::MalformedLine)?;
            self.at += 1;
            match character as u32 {
                0x22 => return Ok(text),
                0x5C => text.push(self.parse_escape()?),
                code if code < 0x20 => return Err(WireError::MalformedLine),
                _ => text.push(character),
            }
        }
    }

    /// Parses one escape sequence after the backslash.
    fn parse_escape(&mut self) -> Result<char, WireError> {
        let escaped = self.peek().ok_or(WireError::MalformedLine)?;
        self.at += 1;
        let decoded = match escaped {
            'n' => char::from_u32(0x0A),
            'r' => char::from_u32(0x0D),
            't' => char::from_u32(0x09),
            'u' => char::from_u32(self.parse_unicode_escape()?),
            other => char::from_u32(other as u32),
        };
        decoded.ok_or(WireError::MalformedLine)
    }

    /// Parses the four hex digits of one \u escape.
    fn parse_unicode_escape(&mut self) -> Result<u32, WireError> {
        let mut digits = String::new();
        for _ in 0..4 {
            let digit = self.peek().ok_or(WireError::MalformedLine)?;
            self.at += 1;
            if !digit.is_ascii_hexdigit() {
                return Err(WireError::MalformedLine);
            }
            digits.push(digit);
        }
        u32::from_str_radix(&digits, 16).map_err(|_| WireError::MalformedLine)
    }

    /// Parses one number.
    fn parse_number(&mut self) -> Result<Json, WireError> {
        let start = self.at;
        if self.peek() == Some('-') {
            self.at += 1;
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.at += 1;
        }
        let raw: String = self.chars[start..self.at].iter().collect();
        let number = raw.parse::<i64>().map_err(|_| WireError::MalformedLine)?;
        Ok(Json::Number(number))
    }

    /// Parses one bare word (true, false, null).
    fn parse_word(&mut self, word: &str, value: Json) -> Result<Json, WireError> {
        self.skip_spaces();
        for expected in word.chars() {
            match self.peek() {
                Some(character) if character == expected => {
                    self.at += 1;
                }
                _ => return Err(WireError::MalformedLine),
            }
        }
        Ok(value)
    }

    /// Parses one object.
    fn parse_object(&mut self) -> Result<Json, WireError> {
        self.eat('{')?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_spaces();
        if self.peek() == Some('}') {
            self.at += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_spaces();
            let key = self.parse_text()?;
            self.eat(':')?;
            let value = self.parse_value()?;
            fields.push((key, value));
            self.skip_spaces();
            match self.peek() {
                Some(',') => {
                    self.at += 1;
                }
                Some('}') => {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                _ => return Err(WireError::MalformedLine),
            }
        }
    }

    /// Parses one array.
    fn parse_array(&mut self) -> Result<Json, WireError> {
        self.eat('[')?;
        let mut items: Vec<Json> = Vec::new();
        self.skip_spaces();
        if self.peek() == Some(']') {
            self.at += 1;
            return Ok(Json::Array(items));
        }
        loop {
            let item = self.parse_value()?;
            items.push(item);
            self.skip_spaces();
            match self.peek() {
                Some(',') => {
                    self.at += 1;
                }
                Some(']') => {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(WireError::MalformedLine),
            }
        }
    }
}
