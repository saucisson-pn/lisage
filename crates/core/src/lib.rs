//! lisage-core: level 1 - canonical storage: the pool port and its
//! arena (M2-5, issue #17). This crate implements the core contract
//! carried by `lisage-algebra` (re-exported as [`interface`]), the
//! SOCLE reduction chain its arena dispatches at every handle
//! creation (re-exported as [`reduction`], ADR-0102, draft), the
//! attributed transductions that read and write through that port
//! (re-exported as [`transduction`], M2-7, issue #19), and the
//! saturation kernels that chain a step transduction into its
//! growing fixpoint over the pool - the rounds kernel of
//! [`saturate`] and the in-place kernel of [`inplace`], driven by
//! the level memory of [`step`] (M2-8, issue #20, specification 7) -
//! narrates through [`observer::Observer`] - the kernel side
//! through the trace vocabulary of [`trace`] (M2-9, issue #21) -
//! and crosses its errors typed through [`error::CoreError`]
//! (ADR-0103, draft).
//!
//! Amended at M2-11 (issue #23): the arena becomes the two-plane pool
//! - the split `NodeId` routed to the per-class arenas ([`classes`]), the
//!   unique table without form clone ([`unique`]), the planes, the garbage
//!   collection and the profiled compaction ([`biplan`]).
//!
//! Amended at M2-12 (issue #24): the relative forms of the anchors
//! (re-exported as [`relative`]) - the pool stays blind, the reading
//! stays on the algebra side.
//!
//! Amended at M2-13 (issue #25): the continuous delta (re-exported
//! as [`region`] and [`dbm`]) - the region keys and the difference
//! bound matrices declared on the controller side, the pool does not
//! change.
//!
//! Amended at M2-14 (issue #26): the workshop kernel ([`workshop`]) -
//! the typed request over the real pool, the measured triptych
//! (shared, paths, unfolded), no phantom control; the pool does not
//! change.
//!
//! Amended at M2-16 (issue #28): the classic BDD instance ([`bdd`])
//! - the witness reading of identical reproduction (statement C6)
//!   over the amended contract, the arcs always explicit - and the
//!   structured orders of the sentential installations (re-exported
//!   as [`vtree`]).
//!
//! Amended at M2-17 (issue #29): the merge of the independent pools
//! ([`merge`]) - the pool stays single-threaded, the independence is
//! per pool, the merge is the combination point (ADR-0113, draft), and the counting allocator of the core gates ([`counting`]) with it - the allocation traffic of a deterministic construction becomes a pinned CI threshold, never a flaky timing.

pub mod arena;
pub mod bdd;
pub mod biplan;
pub mod classes;
pub mod counting;
pub mod error;
pub mod inplace;
pub mod merge;
pub mod observer;
pub mod saturate;
pub mod step;
pub mod trace;
pub(crate) mod unique;
pub mod workshop;

pub use lisage_algebra::dbm;
pub use lisage_algebra::domain;
pub use lisage_algebra::interface;
pub use lisage_algebra::lowering;
pub use lisage_algebra::reduction;
pub use lisage_algebra::region;
pub use lisage_algebra::relative;
pub use lisage_algebra::transduction;
pub use lisage_algebra::vtree;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-core"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-core");
    }
}

