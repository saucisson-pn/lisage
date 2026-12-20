//! Narration port of the core (M2-2, issue #14): observers receive the
//! pool-side events. The kernel-side trace vocabulary lives in
//! [`crate::trace`] (ADR-0104, draft); this port keeps the pool
//! side. `Send`/`Sync` frozen (ADR-0103, decision 5).

use crate::interface::Handle;

/// Rules of the minimal core observable from the pool (nomenclature of
/// the reduction rules, section 5): the share side lives in the pool;
/// the transparent and absorb sides live in the controllers; the
/// section side fires when a designated group rebased a stored form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReductionRule {
    /// R-share: a read hit an already interned form.
    Share,
    /// R-transparent: a value read through the default.
    Transparent,
    /// R-absorb: a value absorbed by the default.
    Absorb,
    /// R-section: the pool rebased the form through the designated
    /// group, the base argument rising onto the incoming edge. Not
    /// emitted for a collapsed form: its section never stored.
    Section,
    /// R-fix: a Fixing channel term erased a non-neutral accumulation
    /// at the seam (ADR-0114).
    Fix,
}

/// Event sent to the observers: handles only, never forms - the pool
/// stays blind and the trace stays cheap.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CoreEvent {
    /// A form was interned.
    Intern {
        /// Handle of the interned form.
        handle: Handle,
    },
    /// A read hit the canonical node (R-share).
    Share {
        /// Handle of the shared node.
        handle: Handle,
    },
    /// A reduction fired on a handle.
    Reduce {
        /// Rule that fired.
        rule: ReductionRule,
        /// Handle the rule fired on.
        handle: Handle,
    },
}

/// Narration port (ADR-0103, decision 9): observers see the pool-side
/// events; the pool never relies on them. Implementations must not
/// reenter the pool.
pub trait Observer: Send + Sync {
    /// Receive an event.
    fn on_event(&self, event: &CoreEvent);

    /// Receive a kernel-side trace event (M2-9, issue #21): the
    /// runner registers, the memory observability and the local
    /// fires. The default discards them - the trace stays off
    /// unless an observer opts in.
    fn on_trace(&self, _event: &crate::trace::TraceEvent) {}
}

/// Observer that discards every event.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct NoOperationObserver;

impl Observer for NoOperationObserver {
    fn on_event(&self, _event: &CoreEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::interface::{Anchor, ControllerId, NodeId};
    use std::sync::Mutex;

    fn assert_send_sync<Bound: ?Sized + Send + Sync>() {}

    fn handle(node: u32) -> Handle {
        Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(node),
        }
    }

    fn intern(node: u32) -> CoreEvent {
        CoreEvent::Intern {
            handle: handle(node),
        }
    }

    fn share(node: u32) -> CoreEvent {
        CoreEvent::Share {
            handle: handle(node),
        }
    }

    fn reduce(rule: ReductionRule, node: u32) -> CoreEvent {
        CoreEvent::Reduce {
            rule,
            handle: handle(node),
        }
    }

    struct RecordingObserver {
        seen: Mutex<Vec<&'static str>>,
    }

    impl Observer for RecordingObserver {
        fn on_event(&self, event: &CoreEvent) {
            let name = match event {
                CoreEvent::Intern { .. } => "intern",
                CoreEvent::Share { .. } => "share",
                CoreEvent::Reduce {
                    rule: ReductionRule::Share,
                    ..
                } => "reduce-share",
                CoreEvent::Reduce {
                    rule: ReductionRule::Transparent,
                    ..
                } => "reduce-transparent",
                CoreEvent::Reduce {
                    rule: ReductionRule::Absorb,
                    ..
                } => "reduce-absorb",
                CoreEvent::Reduce {
                    rule: ReductionRule::Section,
                    ..
                } => "reduce-section",
                &CoreEvent::Reduce {
                    rule: ReductionRule::Fix,
                    ..
                } => "reduce-fix",
            };
            self.seen.lock().expect("observer lock poisoned").push(name);
        }
    }

    #[test]
    fn observers_receive_the_pool_events() {
        let observer = RecordingObserver {
            seen: Mutex::new(Vec::new()),
        };
        observer.on_event(&intern(1));
        observer.on_event(&share(1));
        observer.on_event(&reduce(ReductionRule::Absorb, 2));
        let seen = observer.seen.lock().expect("observer lock poisoned");
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0], "intern");
        assert_eq!(seen[1], "share");
        assert_eq!(seen[2], "reduce-absorb");
    }

    #[test]
    fn no_op_observer_discards_events() {
        let observer = NoOperationObserver;
        let observer: &dyn Observer = &observer;
        observer.on_event(&intern(1));
        observer.on_event(&share(1));
        observer.on_event(&reduce(ReductionRule::Transparent, 2));
        // The discard contract is zero state: any field added to
        // NoOperationObserver (a step toward recording) fails this assertion.
        assert_eq!(std::mem::size_of::<NoOperationObserver>(), 0);
    }

    #[test]
    fn observers_are_send_and_sync() {
        assert_send_sync::<NoOperationObserver>();
        assert_send_sync::<RecordingObserver>();
        assert_send_sync::<dyn Observer>();
    }
}
