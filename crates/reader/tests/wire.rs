use lisage_core::interface::NodeId;
use lisage_core::trace::*;
use lisage_reader::wire::*;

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
