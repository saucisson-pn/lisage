//! The replay kernel of the trace (M2-9, issue #21): it replays a
//! recorded trace under the invariants, so a front can trust what it
//! reads. The span discipline closes every opened span in order; the
//! S channel invariant (count(Synthesized) == count(VisitExit),
//! ADR-0104, draft) holds on the whole stream; a violation names the
//! error. The rebuilt records feed the deterministic SVG of the svg
//! module.

use lisage_core::interface::NodeId;
use lisage_core::trace::{SpanId, SpanKind, TraceEvent};

/// One rebuilt span, in opening order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SpanRecord {
    /// The span identifier.
    pub span: SpanId,
    /// The kind of the span.
    pub kind: SpanKind,
    /// The index of the opening event in the stream.
    pub opened_at: usize,
    /// The index of the closing event in the stream.
    pub closed_at: usize,
}

/// One rebuilt local fire.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FireRecord {
    /// The fire number, one-based.
    pub number: u32,
    /// The level of the fire.
    pub level: u32,
    /// The node before the fire.
    pub before: NodeId,
    /// The local image of the fire.
    pub image: NodeId,
    /// The merged node after the fire.
    pub merged: NodeId,
    /// Whether the fire closed the local fixpoint.
    pub sterile: bool,
}

/// A replay error: the error names what broke.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReplayError {
    /// A close without a matching open on top of the stack.
    UnmatchedClose(SpanId),
    /// A span left open at the end of the stream.
    UnclosedSpan(SpanId),
    /// The S channel invariant broke.
    BrokenInvariant {
        /// The count of Synthesized events.
        synthesized: usize,
        /// The count of VisitExit events.
        visit_exits: usize,
    },
}

/// The rebuilt trace.
#[derive(Clone, PartialEq, Debug)]
pub struct Replay {
    /// The replayed events, in order.
    pub events: Vec<TraceEvent>,
    /// The rebuilt spans, in opening order.
    pub spans: Vec<SpanRecord>,
    /// The rebuilt fires, in firing order.
    pub fires: Vec<FireRecord>,
    /// The memory states, in emission order.
    pub memory_states: Vec<(u64, usize)>,
    /// The count of Synthesized events.
    pub synthesized: usize,
    /// The count of VisitExit events.
    pub visit_exits: usize,
}

/// The mutable state of one replay pass.
struct ReplayState {
    spans: Vec<SpanRecord>,
    stack: Vec<(SpanId, usize)>,
    fires: Vec<FireRecord>,
    memory_states: Vec<(u64, usize)>,
    synthesized: usize,
    visit_exits: usize,
}

/// Applies one event to the replay state.
fn apply_event(
    state: &mut ReplayState,
    event: &TraceEvent,
    index: usize,
) -> Result<(), ReplayError> {
    match event {
        TraceEvent::SpanOpen { span, kind, .. } => {
            state.spans.push(SpanRecord {
                span: *span,
                kind: *kind,
                opened_at: index,
                closed_at: index,
            });
            state.stack.push((*span, state.spans.len() - 1));
        }
        TraceEvent::SpanClose { span } => {
            let at = match state.stack.last() {
                Some((open, at)) if open == span => *at,
                _ => return Err(ReplayError::UnmatchedClose(*span)),
            };
            state.stack.pop();
            state.spans[at].closed_at = index;
        }
        TraceEvent::Synthesized { .. } => state.synthesized += 1,
        TraceEvent::VisitExit { .. } => state.visit_exits += 1,
        TraceEvent::MemoryState {
            version, entries, ..
        } => {
            state.memory_states.push((*version, *entries));
        }
        TraceEvent::LocalFire {
            number,
            level,
            before,
            image,
            merged,
            ..
        } => {
            state.fires.push(FireRecord {
                number: *number,
                level: *level,
                before: *before,
                image: *image,
                merged: *merged,
                sterile: merged == before,
            });
        }
        TraceEvent::OpStart { .. }
        | TraceEvent::OpEnd { .. }
        | TraceEvent::VisitEntry { .. }
        | TraceEvent::MemoryRead { .. } => {}
    }
    Ok(())
}

/// Replays a trace under the invariants.
pub fn replay(events: &[TraceEvent]) -> Result<Replay, ReplayError> {
    let mut state = ReplayState {
        spans: Vec::new(),
        stack: Vec::new(),
        fires: Vec::new(),
        memory_states: Vec::new(),
        synthesized: 0,
        visit_exits: 0,
    };
    for (index, event) in events.iter().enumerate() {
        apply_event(&mut state, event, index)?;
    }
    if let Some((span, _)) = state.stack.last() {
        return Err(ReplayError::UnclosedSpan(*span));
    }
    if state.synthesized != state.visit_exits {
        return Err(ReplayError::BrokenInvariant {
            synthesized: state.synthesized,
            visit_exits: state.visit_exits,
        });
    }
    Ok(Replay {
        events: events.to_vec(),
        spans: state.spans,
        fires: state.fires,
        memory_states: state.memory_states,
        synthesized: state.synthesized,
        visit_exits: state.visit_exits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_core::trace::TraceVal;

    fn sample() -> Vec<TraceEvent> {
        let span = Some(SpanId(1));
        vec![
            TraceEvent::SpanOpen {
                span: SpanId(1),
                kind: SpanKind::Op,
                lane: 0,
            },
            TraceEvent::OpStart {
                fingerprint: 7,
                span,
            },
            TraceEvent::VisitEntry {
                node: NodeId(1),
                span,
            },
            TraceEvent::VisitExit {
                node: NodeId(1),
                result: NodeId(1),
                span,
            },
            TraceEvent::Synthesized {
                node: NodeId(1),
                value: TraceVal::integer(3),
                span,
            },
            TraceEvent::MemoryState {
                version: 1,
                entries: 1,
                span,
            },
            TraceEvent::OpEnd { span },
            TraceEvent::SpanClose { span: SpanId(1) },
        ]
    }

    #[test]
    fn the_replay_rebuilds_the_spans_and_the_counters() {
        let events = sample();
        let replayed = replay(&events).expect("the sample replays");
        assert_eq!(replayed.spans.len(), 1, "the op span is rebuilt");
        assert_eq!(replayed.spans[0].opened_at, 0, "the span opens at zero");
        assert_eq!(
            replayed.spans[0].closed_at, 7,
            "the span closes at its close event"
        );
        assert_eq!(replayed.synthesized, 1, "the S channel counts one");
        assert_eq!(replayed.visit_exits, 1, "the visits complete one");
        assert_eq!(
            replayed.memory_states,
            vec![(1, 1)],
            "the memory state is kept"
        );
        assert!(replayed.fires.is_empty(), "the sample fires nothing");
    }

    #[test]
    fn the_replay_records_the_fires() {
        let events = vec![
            TraceEvent::SpanOpen {
                span: SpanId(1),
                kind: SpanKind::Fire,
                lane: 0,
            },
            TraceEvent::LocalFire {
                number: 1,
                level: 2,
                before: NodeId(1),
                image: NodeId(2),
                merged: NodeId(1),
                span: None,
            },
            TraceEvent::SpanClose { span: SpanId(1) },
        ];
        let replayed = replay(&events).expect("the fire trace replays");
        assert_eq!(replayed.fires.len(), 1, "the fire is recorded");
        assert!(
            replayed.fires[0].sterile,
            "a sterile fire merges its before"
        );
    }

    #[test]
    fn the_replay_rejects_a_broken_s_channel() {
        let events = vec![TraceEvent::VisitExit {
            node: NodeId(1),
            result: NodeId(1),
            span: None,
        }];
        assert_eq!(
            replay(&events),
            Err(ReplayError::BrokenInvariant {
                synthesized: 0,
                visit_exits: 1
            }),
            "the invariant breaks the replay by name"
        );
    }

    #[test]
    fn the_replay_rejects_an_unclosed_span() {
        let events = vec![TraceEvent::SpanOpen {
            span: SpanId(9),
            kind: SpanKind::Op,
            lane: 0,
        }];
        assert_eq!(
            replay(&events),
            Err(ReplayError::UnclosedSpan(SpanId(9))),
            "an unclosed span breaks the replay"
        );
    }

    #[test]
    fn the_replay_rejects_an_unmatched_close() {
        let events = vec![
            TraceEvent::SpanOpen {
                span: SpanId(1),
                kind: SpanKind::Op,
                lane: 0,
            },
            TraceEvent::SpanClose { span: SpanId(2) },
        ];
        assert_eq!(
            replay(&events),
            Err(ReplayError::UnmatchedClose(SpanId(2))),
            "an unmatched close breaks the replay"
        );
    }
}
