//! Kernel-side trace vocabulary (M2-9, issue #21): the bounded value
//! ADT, the span machinery and the trace events of the runner and
//! the saturation kernels. The pool side keeps its own minimal
//! vocabulary ([`crate::observer::CoreEvent`]); this module carries
//! the kernel side - the operation and visit registers of the runner
//! ([`crate::step`]), the observed reads of the level memory
//! (ADR-0104, draft) and the local fires of the in-place kernel
//! ([`crate::inplace`]).
//!
//! Emission is observer-gated: a runner built without an observer
//! emits nothing - the trace stays off unless an observer opts in
//! (feature behind a flag, default off). The spans live on a
//! thread-local stack, so nested kernels share one timeline per
//! thread; the span boundaries define the spans and carry none,
//! every other event is contextualized with the current span.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::interface::NodeId;
use crate::observer::Observer;

/// Maximum number of tokens in a traced set or map before elision.
pub const TRACE_VAL_MAX_TOKENS: usize = 64;
/// Maximum number of characters in a traced text before truncation.
pub const TRACE_VAL_MAX_TEXT: usize = 256;

/// Identifier of a span: unique per process, minted in open order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpanId(pub u64);

/// The sequential lane: zero, distinct from the parallel-milestone
/// lanes ADR-0104 reserves.
pub const SEQUENTIAL_LANE: u32 = 0;

/// The counter of span identifiers: it starts at one, so the null
/// span of a non-nullable wire stays distinct.
static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The spans open on this thread, the innermost last.
    static SPAN_STACK: RefCell<Vec<SpanId>> = const { RefCell::new(Vec::new()) };
}

/// The kinds of spans (v1): the operation spans of the runner, the
/// visit spans of the memoizing pass, the fire spans of the in-place
/// kernel.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SpanKind {
    /// One run of the step runner.
    Op,
    /// One memoizing visit of a node.
    Visit,
    /// One level-local fire of the in-place kernel.
    Fire,
}

/// A guard that closes its span when dropped, so the error paths
/// close their spans too.
pub(crate) struct SpanGuard {
    span: SpanId,
}

impl SpanGuard {
    /// The span the guard holds.
    pub(crate) fn span(&self) -> SpanId {
        self.span
    }
}

impl Drop for SpanGuard {
    fn drop(&mut self) {
        SPAN_STACK.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

/// Opens a span: mints an identifier and pushes it on the
/// thread-local stack. Drop the guard when the span ends.
pub(crate) fn push_span() -> SpanGuard {
    let span = SpanId(NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed));
    SPAN_STACK.with(|stack| stack.borrow_mut().push(span));
    SpanGuard { span }
}

/// The current span of the thread, `None` outside any span.
pub(crate) fn current_span() -> Option<SpanId> {
    SPAN_STACK.with(|stack| stack.borrow().last().copied())
}

/// Sends an event to an observer after contextualizing it with the
/// current span.
pub(crate) fn emit_to(observer: &dyn Observer, mut event: TraceEvent) {
    event.set_span(current_span());
    observer.on_trace(&event);
}

/// The bounded value ADT of the trace (ADR-0104, draft): the wire
/// carries integers, texts, sets, maps and elisions, nothing else.
/// The caps keep a traced value bounded whatever the step traces, and
/// the elision marks what the caps dropped. The lazy fragments of
/// the original vocabulary are not carried over: the emission is
/// observer-gated, so the values are formatted eagerly on the
/// observed path only.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TraceVal {
    /// A traced integer.
    Integer(i64),
    /// A traced text, truncated at [`TRACE_VAL_MAX_TEXT`] characters.
    Text(String),
    /// A traced set, capped at [`TRACE_VAL_MAX_TOKENS`] values.
    Set(Vec<TraceVal>),
    /// A traced map, capped at [`TRACE_VAL_MAX_TOKENS`] pairs.
    Map(Vec<(TraceVal, TraceVal)>),
    /// A value the caps dropped, or a field that carries nothing.
    Elided,
}

impl TraceVal {
    /// A traced integer.
    pub fn integer(value: i64) -> Self {
        TraceVal::Integer(value)
    }

    /// A traced text: the value truncates at [`TRACE_VAL_MAX_TEXT`]
    /// characters, the truncation marked by an ellipsis.
    pub fn text(value: String) -> Self {
        if value.chars().count() <= TRACE_VAL_MAX_TEXT {
            return TraceVal::Text(value);
        }
        let mut truncated: String = value.chars().take(TRACE_VAL_MAX_TEXT).collect();
        truncated.push('…');
        TraceVal::Text(truncated)
    }

    /// A traced set: the values cap at [`TRACE_VAL_MAX_TOKENS`]
    /// tokens, the cap marked by an [`TraceVal::Elided`] sentinel.
    pub fn set(values: Vec<TraceVal>) -> Self {
        if values.len() <= TRACE_VAL_MAX_TOKENS {
            return TraceVal::Set(values);
        }
        let mut capped: Vec<TraceVal> = values.into_iter().take(TRACE_VAL_MAX_TOKENS).collect();
        capped.push(TraceVal::Elided);
        TraceVal::Set(capped)
    }

    /// A traced map: the pairs cap the same way.
    pub fn map(pairs: Vec<(TraceVal, TraceVal)>) -> Self {
        if pairs.len() <= TRACE_VAL_MAX_TOKENS {
            return TraceVal::Map(pairs);
        }
        let mut capped: Vec<(TraceVal, TraceVal)> =
            pairs.into_iter().take(TRACE_VAL_MAX_TOKENS).collect();
        capped.push((TraceVal::Elided, TraceVal::Elided));
        TraceVal::Map(capped)
    }

    /// The display rendering: integers as-is, texts as-is, sets as
    /// `{a, b}`, maps as `{k: v}`, elisions as an ellipsis.
    pub fn render(&self) -> String {
        match self {
            TraceVal::Integer(value) => format!("{value}"),
            TraceVal::Text(text) => text.clone(),
            TraceVal::Set(values) => format!(
                "{{{}}}",
                values
                    .iter()
                    .map(|value| value.render())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            TraceVal::Map(pairs) => format!(
                "{{{}}}",
                pairs
                    .iter()
                    .map(|(key, value)| format!("{}: {}", key.render(), value.render()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            TraceVal::Elided => "…".to_string(),
        }
    }
}

/// The kernel-side trace events (v1, English): the span boundaries,
/// the operation and visit registers of the runner, the S channel -
/// one `Synthesized` per completed visit, the memo hits included,
/// hence the invariant `count(Synthesized) == count(VisitExit)` - the
/// observed reads of the level memory, its state at the end of every
/// operation, and the local fires of the in-place kernel. The wire
/// format and the replay kernel live in `lisage-reader`.
#[derive(Clone, PartialEq, Debug)]
pub enum TraceEvent {
    /// A span opens. Defines a span, carries none.
    SpanOpen {
        /// The opened span.
        span: SpanId,
        /// The kind of the span.
        kind: SpanKind,
        /// The lane of the span (zero: the execution is sequential).
        lane: u32,
    },
    /// A span closes. Defines a span, carries none.
    SpanClose {
        /// The closed span.
        span: SpanId,
    },
    /// The start of an operation, right after the `Op` span opens.
    OpStart {
        /// The fingerprint of the step transduction being run.
        fingerprint: u64,
        /// The current span.
        span: Option<SpanId>,
    },
    /// The end of an operation, right before the `Op` span closes -
    /// the `MemoryState` event sits just before it.
    OpEnd {
        /// The current span.
        span: Option<SpanId>,
    },
    /// The entry of a node visit. A memo hit re-emits the visit: it
    /// completes one, and the S channel must show what the parent
    /// aggregates.
    VisitEntry {
        /// The visited node.
        node: NodeId,
        /// The current span.
        span: Option<SpanId>,
    },
    /// The exit of a node visit.
    VisitExit {
        /// The visited node.
        node: NodeId,
        /// The resulting node of the visit.
        result: NodeId,
        /// The current span.
        span: Option<SpanId>,
    },
    /// The S channel: the synthesized attribute at a completed
    /// visit - full visits and memo hits alike.
    Synthesized {
        /// The visited node.
        node: NodeId,
        /// The synthesized attribute, formatted eagerly.
        value: TraceVal,
        /// The current span.
        span: Option<SpanId>,
    },
    /// An observed read of the level memory by `phi_out`: the
    /// consulted key, whether an entry was stored, and the stored
    /// value - elided on a miss (ADR-0104, draft).
    MemoryRead {
        /// The node of the consulted key.
        node: NodeId,
        /// The level of the consulted key.
        level: u32,
        /// Whether an entry was stored at the key.
        hit: bool,
        /// The stored value, elided on a miss.
        value: TraceVal,
        /// The current span.
        span: Option<SpanId>,
    },
    /// The state of the level memory at the end of an operation: its
    /// version and its number of entries - the `(0, 0)` witness of a
    /// nil memory.
    MemoryState {
        /// The memory version at the end of the operation.
        version: u64,
        /// The number of stored entries.
        entries: usize,
        /// The current span.
        span: Option<SpanId>,
    },
    /// One local fire of the in-place kernel, in firing order - the
    /// trace-level counterpart of the iterations count. A sterile
    /// fire (`merged == before`) closes the local fixpoint.
    LocalFire {
        /// The fire number, one-based.
        number: u32,
        /// The level the fire happened at.
        level: u32,
        /// The node before the fire.
        before: NodeId,
        /// The local image the level runner computed.
        image: NodeId,
        /// The node after the union of the two.
        merged: NodeId,
        /// The fire span.
        span: Option<SpanId>,
    },
}

impl TraceEvent {
    /// Attaches a span to the event. The span boundaries define the
    /// spans and are left untouched.
    pub fn set_span(&mut self, span: Option<SpanId>) {
        match self {
            TraceEvent::SpanOpen { .. } | TraceEvent::SpanClose { .. } => {}
            TraceEvent::OpStart { span: slot, .. }
            | TraceEvent::OpEnd { span: slot, .. }
            | TraceEvent::VisitEntry { span: slot, .. }
            | TraceEvent::VisitExit { span: slot, .. }
            | TraceEvent::Synthesized { span: slot, .. }
            | TraceEvent::MemoryRead { span: slot, .. }
            | TraceEvent::MemoryState { span: slot, .. }
            | TraceEvent::LocalFire { span: slot, .. } => *slot = span,
        }
    }

    /// The span the event carries, `None` for the boundaries.
    pub fn span(&self) -> Option<SpanId> {
        match self {
            TraceEvent::SpanOpen { .. } | TraceEvent::SpanClose { .. } => None,
            TraceEvent::OpStart { span, .. }
            | TraceEvent::OpEnd { span, .. }
            | TraceEvent::VisitEntry { span, .. }
            | TraceEvent::VisitExit { span, .. }
            | TraceEvent::Synthesized { span, .. }
            | TraceEvent::MemoryRead { span, .. }
            | TraceEvent::MemoryState { span, .. }
            | TraceEvent::LocalFire { span, .. } => *span,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_span_stack_nests_and_closes() {
        assert_eq!(current_span(), None, "the stack starts empty");
        let outer = push_span();
        let inner = push_span();
        assert_eq!(
            current_span(),
            Some(inner.span()),
            "the innermost span reads"
        );
        assert_ne!(outer.span(), inner.span(), "the spans differ");
        drop(inner);
        assert_eq!(
            current_span(),
            Some(outer.span()),
            "the drop closes the inner span"
        );
        drop(outer);
        assert_eq!(current_span(), None, "the stack ends empty");
    }

    #[test]
    fn the_value_adt_bounds_itself() {
        let long = TraceVal::text("a".repeat(300));
        let mut expected = "a".repeat(TRACE_VAL_MAX_TEXT);
        expected.push('…');
        assert_eq!(
            long,
            TraceVal::Text(expected),
            "the text truncates at the cap"
        );
        let big = TraceVal::set((0..70).map(TraceVal::integer).collect());
        let TraceVal::Set(values) = big else {
            panic!("the set stays a set");
        };
        assert_eq!(values.len(), TRACE_VAL_MAX_TOKENS + 1, "the sentinel sits");
        assert_eq!(
            *values.last().expect("the sentinel exists"),
            TraceVal::Elided
        );
        let map = TraceVal::map(vec![(
            TraceVal::integer(1),
            TraceVal::text("x".to_string()),
        )]);
        assert_eq!(map.render(), "{1: x}", "the map renders");
        let set = TraceVal::Set(vec![TraceVal::integer(1), TraceVal::Elided]);
        assert_eq!(set.render(), "{1, …}", "the elision renders");
    }

    #[test]
    fn the_boundary_events_stay_span_free() {
        let span = SpanId(1);
        let mut open = TraceEvent::SpanOpen {
            span,
            kind: SpanKind::Op,
            lane: SEQUENTIAL_LANE,
        };
        open.set_span(Some(span));
        assert_eq!(open.span(), None, "the boundaries carry no span");
        let mut fire = TraceEvent::LocalFire {
            number: 1,
            level: 1,
            before: NodeId(1),
            image: NodeId(2),
            merged: NodeId(3),
            span: None,
        };
        fire.set_span(Some(span));
        assert_eq!(fire.span(), Some(span), "the fire carries its span");
    }
}
