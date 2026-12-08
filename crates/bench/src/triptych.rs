//! The A/B/C differential harness over the corpus (M2-3, issue #15),
//! wired from this first oracle commit like the original repository's
//! charter (M1-7 there): path A is the reference interpreter (the
//! truth, explicit and DD-free), path B the fixed-order decision
//! diagram, path C Lisage with the planner (runtime order). B and C
//! are not installed yet; the real differential tests are committed
//! red (`#[ignore]`) and one-ignored by the issue that installs the
//! lane.

use crate::philosophers;
use crate::window;
use lisage_lang::interpreter::count;

/// A corpus charge: one golden-thread model at one bounded size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Charge {
    /// The philosophers ring, `size` philosophers (n >= 3).
    Philosophers { size: u32 },
    /// The sliding window: `window` cells, bases below `base_bound`.
    Window { window: u32, base_bound: u32 },
}

/// One lane measurement over a charge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Measurement {
    /// Cardinality of the reachable space.
    pub cardinality: u64,
    /// Diagram nodes the lane keeps live: 0 on the explicit path.
    pub nodes_live: u64,
}

/// Honest pending marker of a lane no issue has installed yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pending {
    /// Path B (fixed-order diagram): the kernel chain installs it
    /// (issues #17, #19, #20).
    FixedOrderDiagram,
    /// Path C (Lisage + planner): the planner installs it (issue
    /// #22).
    PlannedLisage,
}

/// Path A: the reference interpreter over the charge.
pub fn lane_a(charge: &Charge) -> Measurement {
    match charge {
        Charge::Philosophers { size } => Measurement {
            cardinality: count(&philosophers::reachability(*size as usize)),
            nodes_live: 0,
        },
        Charge::Window { window, base_bound } => Measurement {
            cardinality: count(&window::reachability(
                *window as usize,
                *base_bound as u64,
            )),
            nodes_live: 0,
        },
    }
}

/// Path B: not installed, the kernel chain delivers it.
pub fn lane_b(_charge: &Charge) -> Result<Measurement, Pending> {
    Err(Pending::FixedOrderDiagram)
}

/// Path C: not installed, the planner delivers it.
pub fn lane_c(_charge: &Charge) -> Result<Measurement, Pending> {
    Err(Pending::PlannedLisage)
}
