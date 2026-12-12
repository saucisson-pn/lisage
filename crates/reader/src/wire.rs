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

pub use crate::json::Json;
pub(crate) use crate::json::{Parser, render_json};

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
fn value_to_json(value: &TraceVal) -> Json {
    match value {
        TraceVal::Integer(number) => {
            Json::Object(vec![("integer".to_string(), Json::Number(*number))])
        }
        TraceVal::Text(text) => Json::Object(vec![("text".to_string(), Json::Text(text.clone()))]),
        TraceVal::Set(values) => Json::Object(vec![(
            "set".to_string(),
            Json::Array(values.iter().map(value_to_json).collect()),
        )]),
        TraceVal::Map(pairs) => Json::Object(vec![(
            "map".to_string(),
            Json::Array(
                pairs
                    .iter()
                    .map(|(key, value)| Json::Array(vec![value_to_json(key), value_to_json(value)]))
                    .collect(),
            ),
        )]),
        TraceVal::Elided => Json::Object(vec![("elided".to_string(), Json::Bool(true))]),
    }
}

/// Reads one traced value from its tagged single-key object.
fn json_to_value(value: &Json) -> Result<TraceVal, WireError> {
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
                values.push(json_to_value(entry)?);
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
                pairs.push((json_to_value(&pair[0])?, json_to_value(&pair[1])?));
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
        TraceEvent::SpanOpen { .. }
        | TraceEvent::SpanClose { .. }
        | TraceEvent::OpStart { .. }
        | TraceEvent::OpEnd { .. } => serialize_lifecycle_event(event),
        TraceEvent::VisitEntry { .. }
        | TraceEvent::VisitExit { .. }
        | TraceEvent::Synthesized { .. }
        | TraceEvent::MemoryRead { .. }
        | TraceEvent::MemoryState { .. }
        | TraceEvent::LocalFire { .. } => serialize_run_event(event),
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

/// Serializes the span-lifecycle events (span and op boundaries).
fn serialize_lifecycle_event(event: &TraceEvent) -> (&'static str, Vec<(&'static str, Json)>) {
    match event {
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
        TraceEvent::VisitEntry { .. }
        | TraceEvent::VisitExit { .. }
        | TraceEvent::Synthesized { .. }
        | TraceEvent::MemoryRead { .. }
        | TraceEvent::MemoryState { .. }
        | TraceEvent::LocalFire { .. } => {
            unreachable!("the dispatcher routes run events to serialize_run_event")
        }
    }
}

/// Serializes the run events (visits, synthesis, memory, fires).
fn serialize_run_event(event: &TraceEvent) -> (&'static str, Vec<(&'static str, Json)>) {
    match event {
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
                ("value", value_to_json(value)),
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
                ("value", value_to_json(value)),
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
        TraceEvent::SpanOpen { .. }
        | TraceEvent::SpanClose { .. }
        | TraceEvent::OpStart { .. }
        | TraceEvent::OpEnd { .. } => {
            unreachable!("the dispatcher routes lifecycle events to serialize_lifecycle_event")
        }
    }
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
    let parser = EVENT_PARSERS
        .iter()
        .find(|(event_name, _)| *event_name == name)
        .map(|(_, parser)| *parser)
        .ok_or(WireError::MalformedLine)?;
    parser(&fields)
}

/// One event parser: the fields of one line to its event.
type EventParser = fn(&[(String, Json)]) -> Result<TraceEvent, WireError>;

/// The event dispatch table: one parser per v1 event name.
const EVENT_PARSERS: &[(&str, EventParser)] = &[
    ("span_open", parse_span_open),
    ("span_close", parse_span_close),
    ("op_start", parse_op_start),
    ("op_end", parse_op_end),
    ("visit_entry", parse_visit_entry),
    ("visit_exit", parse_visit_exit),
    ("synthesized", parse_synthesized),
    ("memory_read", parse_memory_read),
    ("memory_state", parse_memory_state),
    ("local_fire", parse_local_fire),
];

fn parse_span_open(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::SpanOpen {
        span: SpanId(number_field(fields, "span")? as u64),
        kind: json_to_kind(get_field(fields, "kind").ok_or(WireError::MalformedLine)?)?,
        lane: number_field(fields, "lane")? as u32,
    })
}

fn parse_span_close(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::SpanClose {
        span: SpanId(number_field(fields, "span")? as u64),
    })
}

fn parse_op_start(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::OpStart {
        fingerprint: number_field(fields, "fingerprint")? as u64,
        span: span_field(fields, "span")?,
    })
}

fn parse_op_end(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::OpEnd {
        span: span_field(fields, "span")?,
    })
}

fn parse_visit_entry(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::VisitEntry {
        node: node_field(fields, "node")?,
        span: span_field(fields, "span")?,
    })
}

fn parse_visit_exit(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::VisitExit {
        node: node_field(fields, "node")?,
        result: node_field(fields, "result")?,
        span: span_field(fields, "span")?,
    })
}

fn parse_synthesized(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::Synthesized {
        node: node_field(fields, "node")?,
        value: json_to_value(get_field(fields, "value").ok_or(WireError::MalformedLine)?)?,
        span: span_field(fields, "span")?,
    })
}

fn parse_memory_read(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::MemoryRead {
        node: node_field(fields, "node")?,
        level: number_field(fields, "level")? as u32,
        hit: bool_field(fields, "hit")?,
        value: json_to_value(get_field(fields, "value").ok_or(WireError::MalformedLine)?)?,
        span: span_field(fields, "span")?,
    })
}

fn parse_memory_state(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::MemoryState {
        version: number_field(fields, "memory_version")? as u64,
        entries: number_field(fields, "entries")? as usize,
        span: span_field(fields, "span")?,
    })
}

fn parse_local_fire(fields: &[(String, Json)]) -> Result<TraceEvent, WireError> {
    Ok(TraceEvent::LocalFire {
        number: number_field(fields, "number")? as u32,
        level: number_field(fields, "level")? as u32,
        before: node_field(fields, "before")?,
        image: node_field(fields, "image")?,
        merged: node_field(fields, "merged")?,
        span: span_field(fields, "span")?,
    })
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
