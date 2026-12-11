//! The English wire format of the trace (v1, M2-9, issue #21): one
//! JSON object per line, a pinned field order, a hand-written JSON
//! subset (no serde, no new dependency). The version gate rejects
//! the foreign French family by name: a line keyed on "v" (the v0
//! to v7 format of the original repository) errors as ForeignVersion
//! whatever the number; any other version errors as
//! UnsupportedVersion (ADR-0104, draft). TraceVal values travel as
//! tagged single-key objects; the level-memory state renames to
//! memory_version on the wire because the schema key "version" is
//! taken by the gate.

use std::fmt;

use lisage_core::interface::NodeId;
use lisage_core::trace::{SpanId, SpanKind, TraceEvent, TraceVal};

/// The wire version this module writes, and the only one it reads.
pub const TRACE_VERSION: i64 = 1;

/// A wire error: the foreign French family, an unsupported version,
/// a malformed line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WireError {
    /// The line belongs to the foreign French family (key "v").
    ForeignVersion(u32),
    /// The line carries a version this reader cannot read.
    UnsupportedVersion(u32),
    /// The line is not a JSON object the parser can read.
    MalformedLine,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            WireError::ForeignVersion(version) => write!(
                f,
                "foreign trace family: the French v{version} wire is not the English v1"
            ),
            WireError::UnsupportedVersion(version) => {
                write!(
                    f,
                    "unsupported trace version: v{version} (this reader reads v1)"
                )
            }
            WireError::MalformedLine => write!(f, "malformed trace line"),
        }
    }
}

/// The JSON subset of the wire: numbers are i64, texts are String,
/// objects keep their field order (the wire pins it).
#[derive(Clone, PartialEq, Eq, Debug)]
enum Json {
    Number(i64),
    Text(String),
    Bool(bool),
    Null,
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The number of a number field.
    fn as_number(&self) -> Result<i64, WireError> {
        match self {
            Json::Number(number) => Ok(*number),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The text of a text field.
    fn as_text(&self) -> Result<&str, WireError> {
        match self {
            Json::Text(text) => Ok(text),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The flag of a boolean field.
    fn as_bool(&self) -> Result<bool, WireError> {
        match self {
            Json::Bool(flag) => Ok(*flag),
            _ => Err(WireError::MalformedLine),
        }
    }

    /// The items of an array field.
    fn as_array(&self) -> Result<&[Json], WireError> {
        match self {
            Json::Array(items) => Ok(items),
            _ => Err(WireError::MalformedLine),
        }
    }
}

/// Renders one JSON value, compact and deterministic.
fn render_json(value: &Json) -> String {
    let mut out = String::new();
    write_json(&mut out, value);
    out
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
                if index > 0 {
                    out.push(',');
                }
                write_json(out, item);
            }
            out.push(']');
        }
        Json::Object(fields) => {
            out.push('{');
            for (index, (key, item)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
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
struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    /// A parser over one line.
    fn new(line: &str) -> Self {
        Parser {
            chars: line.chars().collect(),
            at: 0,
        }
    }

    /// Skips the spaces.
    fn skip_spaces(&mut self) {
        while matches!(self.chars.get(self.at), Some(c) if c.is_whitespace()) {
            self.at += 1;
        }
    }

    /// The next character, if any.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Whether input remains.
    fn has_more(&self) -> bool {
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
    fn parse_value(&mut self) -> Result<Json, WireError> {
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
            let code = character as u32;
            match code {
                0x22 => return Ok(text),
                0x5C => {
                    let escaped = self.peek().ok_or(WireError::MalformedLine)?;
                    self.at += 1;
                    let decoded = match escaped {
                        'n' => char::from_u32(0x0A),
                        'r' => char::from_u32(0x0D),
                        't' => char::from_u32(0x09),
                        'u' => {
                            let mut digits = String::new();
                            for _ in 0..4 {
                                let digit = self.peek().ok_or(WireError::MalformedLine)?;
                                self.at += 1;
                                if !digit.is_ascii_hexdigit() {
                                    return Err(WireError::MalformedLine);
                                }
                                digits.push(digit);
                            }
                            let code_point = u32::from_str_radix(&digits, 16)
                                .map_err(|_| WireError::MalformedLine)?;
                            char::from_u32(code_point)
                        }
                        other => char::from_u32(other as u32),
                    };
                    match decoded {
                        Some(decoded) => text.push(decoded),
                        None => return Err(WireError::MalformedLine),
                    }
                }
                code if code < 0x20 => return Err(WireError::MalformedLine),
                _ => text.push(character),
            }
        }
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

/// Looks one field up by key.
fn get_field<'a>(fields: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    fields
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// Reads one number field.
fn number_field(fields: &[(String, Json)], key: &str) -> Result<i64, WireError> {
    get_field(fields, key)
        .ok_or(WireError::MalformedLine)?
        .as_number()
}

/// Reads one boolean field.
fn bool_field(fields: &[(String, Json)], key: &str) -> Result<bool, WireError> {
    get_field(fields, key)
        .ok_or(WireError::MalformedLine)?
        .as_bool()
}

/// Reads one node field.
fn node_field(fields: &[(String, Json)], key: &str) -> Result<NodeId, WireError> {
    Ok(NodeId(number_field(fields, key)? as u32))
}

/// Reads one optional span field.
fn span_field(fields: &[(String, Json)], key: &str) -> Result<Option<SpanId>, WireError> {
    let value = get_field(fields, key).ok_or(WireError::MalformedLine)?;
    match value {
        Json::Null => Ok(None),
        Json::Number(id) => Ok(Some(SpanId(*id as u64))),
        _ => Err(WireError::MalformedLine),
    }
}

/// Writes one optional span field.
fn span_to_json(span: Option<SpanId>) -> Json {
    match span {
        Some(SpanId(id)) => Json::Number(id as i64),
        None => Json::Null,
    }
}

/// Writes one span kind.
fn kind_to_json(kind: SpanKind) -> Json {
    Json::Text(
        match kind {
            SpanKind::Op => "op",
            SpanKind::Visit => "visit",
            SpanKind::Fire => "fire",
        }
        .to_string(),
    )
}

/// Reads one span kind.
fn json_to_kind(value: &Json) -> Result<SpanKind, WireError> {
    match value.as_text()? {
        "op" => Ok(SpanKind::Op),
        "visit" => Ok(SpanKind::Visit),
        "fire" => Ok(SpanKind::Fire),
        _ => Err(WireError::MalformedLine),
    }
}

/// Writes one traced value as a tagged single-key object.
fn val_to_json(value: &TraceVal) -> Json {
    match value {
        TraceVal::Integer(number) => {
            Json::Object(vec![("integer".to_string(), Json::Number(*number))])
        }
        TraceVal::Text(text) => Json::Object(vec![("text".to_string(), Json::Text(text.clone()))]),
        TraceVal::Set(values) => Json::Object(vec![(
            "set".to_string(),
            Json::Array(values.iter().map(val_to_json).collect()),
        )]),
        TraceVal::Map(pairs) => Json::Object(vec![(
            "map".to_string(),
            Json::Array(
                pairs
                    .iter()
                    .map(|(key, value)| Json::Array(vec![val_to_json(key), val_to_json(value)]))
                    .collect(),
            ),
        )]),
        TraceVal::Elided => Json::Object(vec![("elided".to_string(), Json::Bool(true))]),
    }
}

/// Reads one traced value from its tagged single-key object.
fn json_to_val(value: &Json) -> Result<TraceVal, WireError> {
    let fields = match value {
        Json::Object(fields) => fields,
        _ => return Err(WireError::MalformedLine),
    };
    if fields.len() != 1 {
        return Err(WireError::MalformedLine);
    }
    let (key, item) = &fields[0];
    match key.as_str() {
        "integer" => Ok(TraceVal::Integer(item.as_number()?)),
        "text" => Ok(TraceVal::Text(item.as_text()?.to_string())),
        "elided" => {
            item.as_bool()?;
            Ok(TraceVal::Elided)
        }
        "set" => {
            let items = item.as_array()?;
            let mut values = Vec::with_capacity(items.len());
            for entry in items {
                values.push(json_to_val(entry)?);
            }
            Ok(TraceVal::Set(values))
        }
        "map" => {
            let items = item.as_array()?;
            let mut pairs = Vec::with_capacity(items.len());
            for entry in items {
                let pair = entry.as_array()?;
                if pair.len() != 2 {
                    return Err(WireError::MalformedLine);
                }
                pairs.push((json_to_val(&pair[0])?, json_to_val(&pair[1])?));
            }
            Ok(TraceVal::Map(pairs))
        }
        _ => Err(WireError::MalformedLine),
    }
}

/// Serializes one event: the version first, the event name second,
/// then the fields in a pinned order, the span last.
pub fn serialize_event(event: &TraceEvent) -> String {
    let (name, fields): (&str, Vec<(&str, Json)>) = match event {
        TraceEvent::SpanOpen { span, kind, lane } => (
            "span_open",
            vec![
                ("span", Json::Number(span.0 as i64)),
                ("kind", kind_to_json(*kind)),
                ("lane", Json::Number(*lane as i64)),
            ],
        ),
        TraceEvent::SpanClose { span } => {
            ("span_close", vec![("span", Json::Number(span.0 as i64))])
        }
        TraceEvent::OpStart { fingerprint, span } => (
            "op_start",
            vec![
                ("fingerprint", Json::Number(*fingerprint as i64)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::OpEnd { span } => ("op_end", vec![("span", span_to_json(*span))]),
        TraceEvent::VisitEntry { node, span } => (
            "visit_entry",
            vec![
                ("node", Json::Number(node.0 as i64)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::VisitExit { node, result, span } => (
            "visit_exit",
            vec![
                ("node", Json::Number(node.0 as i64)),
                ("result", Json::Number(result.0 as i64)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::Synthesized { node, value, span } => (
            "synthesized",
            vec![
                ("node", Json::Number(node.0 as i64)),
                ("value", val_to_json(value)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::MemoryRead {
            node,
            level,
            hit,
            value,
            span,
        } => (
            "memory_read",
            vec![
                ("node", Json::Number(node.0 as i64)),
                ("level", Json::Number(*level as i64)),
                ("hit", Json::Bool(*hit)),
                ("value", val_to_json(value)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::MemoryState {
            version,
            entries,
            span,
        } => (
            "memory_state",
            vec![
                ("memory_version", Json::Number(*version as i64)),
                ("entries", Json::Number(*entries as i64)),
                ("span", span_to_json(*span)),
            ],
        ),
        TraceEvent::LocalFire {
            number,
            level,
            before,
            image,
            merged,
            span,
        } => (
            "local_fire",
            vec![
                ("number", Json::Number(*number as i64)),
                ("level", Json::Number(*level as i64)),
                ("before", Json::Number(before.0 as i64)),
                ("image", Json::Number(image.0 as i64)),
                ("merged", Json::Number(merged.0 as i64)),
                ("span", span_to_json(*span)),
            ],
        ),
    };
    let mut object: Vec<(String, Json)> = vec![
        ("version".to_string(), Json::Number(TRACE_VERSION)),
        ("event".to_string(), Json::Text(name.to_string())),
    ];
    object.extend(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
    );
    render_json(&Json::Object(object))
}

/// Serializes a whole trace, one JSON object per line.
pub fn serialize(events: &[TraceEvent]) -> String {
    let newline = char::from_u32(0x0A).expect("the newline code point");
    let mut out = String::new();
    for (index, event) in events.iter().enumerate() {
        if index > 0 {
            out.push(newline);
        }
        out.push_str(&serialize_event(event));
    }
    out
}

/// Parses one line: the gate reads first, the dispatch second.
pub fn parse_line(line: &str) -> Result<TraceEvent, WireError> {
    let mut parser = Parser::new(line);
    let value = parser.parse_value()?;
    parser.skip_spaces();
    if parser.has_more() {
        return Err(WireError::MalformedLine);
    }
    let fields = match value {
        Json::Object(fields) => fields,
        _ => return Err(WireError::MalformedLine),
    };
    if let Some(foreign) = get_field(&fields, "v") {
        return Err(WireError::ForeignVersion(foreign.as_number()? as u32));
    }
    let version = number_field(&fields, "version")?;
    if version != TRACE_VERSION {
        return Err(WireError::UnsupportedVersion(version as u32));
    }
    let name = get_field(&fields, "event")
        .ok_or(WireError::MalformedLine)?
        .as_text()?;
    match name {
        "span_open" => Ok(TraceEvent::SpanOpen {
            span: SpanId(number_field(&fields, "span")? as u64),
            kind: json_to_kind(get_field(&fields, "kind").ok_or(WireError::MalformedLine)?)?,
            lane: number_field(&fields, "lane")? as u32,
        }),
        "span_close" => Ok(TraceEvent::SpanClose {
            span: SpanId(number_field(&fields, "span")? as u64),
        }),
        "op_start" => Ok(TraceEvent::OpStart {
            fingerprint: number_field(&fields, "fingerprint")? as u64,
            span: span_field(&fields, "span")?,
        }),
        "op_end" => Ok(TraceEvent::OpEnd {
            span: span_field(&fields, "span")?,
        }),
        "visit_entry" => Ok(TraceEvent::VisitEntry {
            node: node_field(&fields, "node")?,
            span: span_field(&fields, "span")?,
        }),
        "visit_exit" => Ok(TraceEvent::VisitExit {
            node: node_field(&fields, "node")?,
            result: node_field(&fields, "result")?,
            span: span_field(&fields, "span")?,
        }),
        "synthesized" => Ok(TraceEvent::Synthesized {
            node: node_field(&fields, "node")?,
            value: json_to_val(get_field(&fields, "value").ok_or(WireError::MalformedLine)?)?,
            span: span_field(&fields, "span")?,
        }),
        "memory_read" => Ok(TraceEvent::MemoryRead {
            node: node_field(&fields, "node")?,
            level: number_field(&fields, "level")? as u32,
            hit: bool_field(&fields, "hit")?,
            value: json_to_val(get_field(&fields, "value").ok_or(WireError::MalformedLine)?)?,
            span: span_field(&fields, "span")?,
        }),
        "memory_state" => Ok(TraceEvent::MemoryState {
            version: number_field(&fields, "memory_version")? as u64,
            entries: number_field(&fields, "entries")? as usize,
            span: span_field(&fields, "span")?,
        }),
        "local_fire" => Ok(TraceEvent::LocalFire {
            number: number_field(&fields, "number")? as u32,
            level: number_field(&fields, "level")? as u32,
            before: node_field(&fields, "before")?,
            image: node_field(&fields, "image")?,
            merged: node_field(&fields, "merged")?,
            span: span_field(&fields, "span")?,
        }),
        _ => Err(WireError::MalformedLine),
    }
}

/// Parses a whole trace, one event per non-empty line.
pub fn parse(lines: &str) -> Result<Vec<TraceEvent>, WireError> {
    let newline = char::from_u32(0x0A).expect("the newline code point");
    lines
        .split(newline)
        .filter(|line| !line.trim().is_empty())
        .map(parse_line)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_events() -> Vec<TraceEvent> {
        let span = Some(SpanId(3));
        vec![
            TraceEvent::SpanOpen {
                span: SpanId(3),
                kind: SpanKind::Op,
                lane: 0,
            },
            TraceEvent::OpStart {
                fingerprint: 0x5A7A,
                span,
            },
            TraceEvent::VisitEntry {
                node: NodeId(1),
                span,
            },
            TraceEvent::VisitExit {
                node: NodeId(1),
                result: NodeId(2),
                span,
            },
            TraceEvent::Synthesized {
                node: NodeId(1),
                value: TraceVal::integer(7),
                span,
            },
            TraceEvent::MemoryRead {
                node: NodeId(1),
                level: 2,
                hit: true,
                value: TraceVal::text("v".to_string()),
                span,
            },
            TraceEvent::MemoryState {
                version: 4,
                entries: 2,
                span,
            },
            TraceEvent::OpEnd { span },
            TraceEvent::LocalFire {
                number: 1,
                level: 2,
                before: NodeId(1),
                image: NodeId(2),
                merged: NodeId(3),
                span,
            },
            TraceEvent::SpanClose { span: SpanId(3) },
        ]
    }

    #[test]
    fn the_wire_round_trips_every_kind() {
        let events = sample_events();
        let text = serialize(&events);
        let parsed = parse(&text).expect("the round trip parses");
        assert_eq!(parsed, events, "the wire keeps every kind");
    }

    #[test]
    fn the_wire_round_trips_nested_values() {
        let value = TraceVal::Map(vec![
            (
                TraceVal::text("k".to_string()),
                TraceVal::Set(vec![TraceVal::integer(1), TraceVal::Elided]),
            ),
            (TraceVal::integer(0), TraceVal::Text(String::new())),
        ]);
        let event = TraceEvent::Synthesized {
            node: NodeId(2),
            value,
            span: None,
        };
        let parsed = parse_line(&serialize_event(&event)).expect("the nested value parses");
        assert_eq!(parsed, event, "the nesting survives");
    }

    #[test]
    fn the_wire_escapes_the_hard_texts() {
        let quote = char::from_u32(0x22).expect("the quote code point");
        let escape = char::from_u32(0x5C).expect("the escape code point");
        let newline = char::from_u32(0x0A).expect("the newline code point");
        let control = char::from_u32(0x01).expect("a control code point");
        let mut text = String::from("a");
        text.push(quote);
        text.push(escape);
        text.push(newline);
        text.push(control);
        let event = TraceEvent::Synthesized {
            node: NodeId(1),
            value: TraceVal::text(text),
            span: None,
        };
        let line = serialize_event(&event);
        assert!(
            !line.contains(newline),
            "the escaped text stays on one line"
        );
        let parsed = parse_line(&line).expect("the escaped line parses");
        assert_eq!(parsed, event, "the hard text survives the wire");
    }

    #[test]
    fn the_gate_rejects_the_foreign_family_by_name() {
        for version in 0u32..8 {
            let line = format!(r#"{{"v":{version},"event":"op_start"}}"#);
            assert_eq!(
                parse_line(&line),
                Err(WireError::ForeignVersion(version)),
                "the French family is rejected by name"
            );
        }
        let line = r#"{"version":2,"event":"op_start"}"#;
        assert_eq!(
            parse_line(line),
            Err(WireError::UnsupportedVersion(2)),
            "the future versions are rejected too"
        );
        assert_eq!(
            parse_line("garbage"),
            Err(WireError::MalformedLine),
            "garbage is malformed"
        );
    }

    #[test]
    fn the_wire_pins_one_exact_line() {
        let event = TraceEvent::SpanClose { span: SpanId(7) };
        let expected = r#"{"version":1,"event":"span_close","span":7}"#;
        assert_eq!(
            serialize_event(&event),
            expected,
            "the line layout is pinned"
        );
    }
}
