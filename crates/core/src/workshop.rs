//! The workshop kernel (M2-14, issue #26): the didactic bench of the
//! rebuild - one request runs a whole scenario through the real pool
//! and returns the triptych the panel displays. The API shape follows
//! the WEB issues #332 and #334 of the original backlog: a typed
//! request - order, reductions (collapse, default), composite anchor -
//! where R-share is never a switch but the measured half (the hits of
//! the unique table); a report - shared, paths, unfolded - under the
//! panel invariant shared <= unfolded; and no phantom control: every
//! exposed control executes. The order positions the levels, the base
//! fragment of the anchor rotates that order, the horizon fragment
//! bounds the enumerated cube, the switches gate the pool chain
//! through the controller the kernel derives from the request. The
//! corpus is the function over the full cube of assignments - one
//! path per assignment, the panel invariant of #334 - so the reject
//! terminal is reachable and the switches bite. The merge is the
//! declared construction union (M2-7, issue #19), the pool the real
//! arena (M2-5, issue #17), and the shared count the reachable corpus
//! after the mark-and-sweep GC: the intermediate merge forms are
//! measured in the collected counter, not in the triptych. The
//! original never delivered the fragment - its #332 and #334 are
//! backlog issues of a Python project, not code; this is a new
//! delivery. Statement C8 (proposal section, work sharing) gains its
//! measured half here: the forms the ring corpus keeps per replica
//! are bounded - the O(1) core plus the boundary term - while the
//! paths grow as the cube.

use crate::arena::Arena;
use crate::interface::Controller;
use crate::interface::ControllerId;
use crate::interface::Fingerprint;
use crate::interface::Form;
use crate::interface::KeyAlgebra;
use crate::interface::Level;
use crate::interface::NodeId;
use crate::interface::Pool;
use crate::observer::NoOpObserver;
use crate::relative::CompositeAnchor;
use crate::relative::Fragment;
use crate::transduction::ANCHOR;
use crate::transduction::MapAxis;
use crate::transduction::MapKeyAxis;
use crate::transduction::merge;

/// Name of the anchor fragment carrying the horizon: the size the
/// kernel executes, absent from the request's other fields (the panel
/// never holds a size control the API would ignore).
const HORIZON_FRAGMENT: &str = "horizon";

/// Name of the anchor fragment carrying the base: the rotation of the
/// reading order, neutral at zero, the relative convention of M2-12.
const BASE_FRAGMENT: &str = "base";

/// The present edge of a presence level (the absent edge spells 0,
/// the designated key the arena absorbs onto the default terminal).
const PRESENT: u8 = 1;

/// The workshop request (WEB issue #334 of the original): the reading
/// order - a permutation of the positions, executed as the level
/// layout - the two reduction switches, and the composite anchor
/// whose base fragment rotates the order and whose horizon fragment
/// bounds the cube. No size field: the horizon is executed, never
/// displayed. No share switch: R-share is the measured half.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkshopRequest {
    /// The reading order: `order[step]` is the scenario position read
    /// at `step`, a permutation of `0..horizon`.
    pub order: Vec<u32>,
    /// R-transparent active (D-trans under the coverage guard).
    pub collapse: bool,
    /// R-absorb active (the designated key onto the default
    /// terminal).
    pub default: bool,
    /// The composite anchor: `base` rotates the order, `horizon`
    /// bounds the cube.
    pub anchor: CompositeAnchor,
}

/// The scenario charge (WEB issue #332 of the original): the value
/// universe in declared order - its first value is the designated
/// default the kernel reads - and the verdict over one total
/// assignment, in scenario position order. The kernel enumerates the
/// cube itself: the panel never feeds it a word list.
pub struct WorkshopCharge<'a> {
    /// The value universe of the scenario, distinct spellings in
    /// canonical order; `values[0]` is the designated default.
    pub values: &'a [u8],
    /// The scenario verdict over one assignment of the cube.
    pub verdict: &'a dyn Fn(&[u8]) -> bool,
}

/// The workshop report (WEB issue #334 of the original): the triptych
/// the panel displays plus the pool telemetry. The invariant of the
/// panel: shared <= unfolded (every shared node classifies at least
/// one prefix of the explicit trie).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WorkshopReport {
    /// The shared nodes: the corpus reachable from its root after the
    /// mark-and-sweep GC, terminals included.
    pub shared: u64,
    /// The paths: one per assignment of the cube, the function the
    /// corpus denotes.
    pub paths: u64,
    /// The unfolded tree: every node of the explicit trie of the
    /// corpus paths, leaves included, no sharing.
    pub unfolded: u64,
    /// The unique-table hits of the build (R-share, the measured
    /// half - never a switch).
    pub hits: u64,
    /// The unique-table misses of the build: the pool load of the
    /// word-by-word union.
    pub creations: u64,
    /// The intermediate merge forms the GC collected: the build's
    /// transient nodes, outside the triptych.
    pub collected: u64,
}

/// The typed boundary of the workshop (ADR-0103, decision 6): a
/// malformed request crosses as a value, an invariant inside the
/// kernel asserts. Milestone variants land with the implementation
/// that can produce them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WorkshopError {
    /// The value universe is empty: the cube holds no assignment.
    EmptyUniverse,
    /// The value universe spells one value twice: the declared order
    /// would rank it twice.
    DuplicateValue(u8),
    /// The anchor carries no horizon fragment: nothing bounds the
    /// cube.
    MissingHorizon,
    /// The horizon fragment is not a positive size.
    HorizonNotPositive(i64),
    /// The horizon does not address its levels: twice the horizon
    /// must fit the level numbers.
    HorizonNotAddressable(i64),
    /// The order does not cover the horizon: its length differs.
    OrderLength { horizon: usize, got: usize },
    /// The order is not a permutation of the positions.
    OrderNotPermutation,
    /// The cube of the horizon overflows the report counters.
    ReportOverflow,
}

impl std::fmt::Display for WorkshopError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            WorkshopError::EmptyUniverse => {
                write!(formatter, "the value universe of the workshop is empty")
            }
            WorkshopError::DuplicateValue(value) => {
                write!(formatter, "the value universe spells {value} twice")
            }
            WorkshopError::MissingHorizon => {
                write!(formatter, "the anchor carries no horizon fragment")
            }
            WorkshopError::HorizonNotPositive(horizon) => {
                write!(formatter, "the horizon {horizon} is not a positive size")
            }
            WorkshopError::HorizonNotAddressable(horizon) => {
                write!(formatter, "the horizon {horizon} does not address its levels")
            }
            WorkshopError::OrderLength { horizon, got } => {
                write!(
                    formatter,
                    "the order covers {got} positions, the horizon wants {horizon}"
                )
            }
            WorkshopError::OrderNotPermutation => {
                write!(formatter, "the order is not a permutation of the positions")
            }
            WorkshopError::ReportOverflow => {
                write!(formatter, "the cube of the horizon overflows the report counters")
            }
        }
    }
}

impl std::error::Error for WorkshopError {}

/// Key algebra of the workshop axis: the presence levels hold the two
/// edge spellings, the value levels the scenario universe in its
/// declared order, the parity matching the axis the kernel declares -
/// presence at the even steps, value at the odd ones (the M2-7 layout,
/// one couple per position read). The designated default of a value
/// level is the first declared value: the scenario orders its
/// universe so its default comes first, and the kernel executes that
/// designation through the ordering.
#[derive(Clone)]
struct WorkshopKeys {
    /// The declared value universe, canonical order.
    values: Vec<u8>,
}

impl KeyAlgebra for WorkshopKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, level: Level) -> u64 {
        if level.0 % 2 == 0 {
            2
        } else {
            self.values.len() as u64
        }
    }

    fn default(&self, level: Level) -> u8 {
        if level.0 % 2 == 0 {
            0
        } else {
            // The designated key of a value level: the first declared
            // value, the scenario's own default.
            self.values[0]
        }
    }

    /// Ordinal rank of a key: the edge spellings rank themselves on
    /// the presence levels, the declared order ranks the values.
    fn rank(&self, level: Level, key: &u8) -> Option<u64> {
        if level.0 % 2 == 0 {
            match *key {
                0 | 1 => Some(u64::from(*key)),
                _ => None,
            }
        } else {
            self.values.iter().position(|value| value == key).map(|index| index as u64)
        }
    }

    /// Inverse of [`KeyAlgebra::rank`].
    fn unrank(&self, level: Level, rank: u64) -> Option<u8> {
        if level.0 % 2 == 0 {
            (rank < 2).then(|| rank as u8)
        } else {
            self.values.get(usize::try_from(rank).ok()?).copied()
        }
    }

    /// A presence/value couple covers the widest cardinality of the
    /// axis (the class-width derivation of M2-11).
    fn sweep_levels(&self) -> u32 {
        4
    }
}

/// The reading controller the kernel derives from the request: the
/// conventional corpus reading of M2-7 over the workshop keys, with
/// the two exposed switches gating the chain - the fingerprint and
/// the gates read the same request fields, so a switch the panel
/// moves is a switch the pool executes (no phantom controls).
#[derive(Clone)]
struct WorkshopReading {
    /// Key algebra of the workshop axis.
    keys: WorkshopKeys,
    /// R-transparent active.
    collapse: bool,
    /// R-absorb active.
    default: bool,
}

impl Controller for WorkshopReading {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = WorkshopKeys;

    fn fingerprint(&self) -> Fingerprint {
        // The designation axis codes the scenario's own default: the
        // first declared value of the universe.
        Fingerprint::compose(
            self.collapse,
            self.default,
            false,
            None,
            u64::from(self.keys.values[0]),
            None,
        )
    }

    fn keys(&self) -> &WorkshopKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        self.collapse
    }

    fn default_active(&self) -> bool {
        self.default
    }
}

/// Runs one workshop request over one scenario charge: validates the
/// typed boundary, derives the controller and the axis from the
/// request, enumerates the cube of assignments in declared order,
/// chains one diagram per assignment (bottom-up, one arc per level,
/// the terminal the verdict), unions the corpus word by word through
/// the declared merge, then measures - the reachable corpus after
/// the mark-and-sweep GC, the explicit trie of the paths, the unique
/// table telemetry.
pub fn run(
    request: &WorkshopRequest,
    charge: &WorkshopCharge<'_>,
) -> Result<WorkshopReport, WorkshopError> {
    if charge.values.is_empty() {
        return Err(WorkshopError::EmptyUniverse);
    }
    let mut sorted = charge.values.to_vec();
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        if pair[0] == pair[1] {
            return Err(WorkshopError::DuplicateValue(pair[0]));
        }
    }
    let horizon_fragment = Fragment::new(HORIZON_FRAGMENT);
    if !request.anchor.fragments().any(|(fragment, _)| fragment.name() == HORIZON_FRAGMENT) {
        return Err(WorkshopError::MissingHorizon);
    }
    let horizon_i64 = request.anchor.shift(&horizon_fragment);
    if horizon_i64 <= 0 {
        return Err(WorkshopError::HorizonNotPositive(horizon_i64));
    }
    if horizon_i64 > i64::from(u32::MAX / 2) {
        return Err(WorkshopError::HorizonNotAddressable(horizon_i64));
    }
    let horizon = horizon_i64 as usize;
    if request.order.len() != horizon {
        return Err(WorkshopError::OrderLength { horizon, got: request.order.len() });
    }
    let mut seen = vec![false; horizon];
    for position in &request.order {
        let index = usize::try_from(*position).map_err(|_| WorkshopError::OrderNotPermutation)?;
        match seen.get_mut(index) {
            Some(flag) if !*flag => *flag = true,
            _ => return Err(WorkshopError::OrderNotPermutation),
        }
    }

    // The axis: one presence/value couple per reading step, the
    // scenario universe on every value level.
    let entries: Vec<MapKeyAxis<u8>> = (0..horizon)
        .map(|step| MapKeyAxis {
            presence: Level(2 * step as u32),
            present: PRESENT,
            absent: 0,
            value: Level(2 * step as u32 + 1),
            values: charge.values.to_vec(),
        })
        .collect();
    let axis = MapAxis::new(entries);

    // The effective reading order: the request's order rotated by the
    // base fragment of the anchor (neutral at zero, the relative
    // convention of M2-12).
    let rotation = request.anchor.shift(&Fragment::new(BASE_FRAGMENT));
    let rotation = rotation.rem_euclid(horizon as i64) as usize;
    let effective: Vec<usize> = (0..horizon)
        .map(|step| request.order[(step + rotation) % horizon] as usize)
        .collect();

    let reading = WorkshopReading {
        keys: WorkshopKeys { values: charge.values.to_vec() },
        collapse: request.collapse,
        default: request.default,
    };
    let mut pool = Arena::new(ControllerId(0), reading.clone(), Box::new(NoOpObserver));

    // The cube, one odometer over the declared order of the values:
    // every assignment exactly once, the corpus unioned word by word.
    let value_count = charge.values.len();
    let cube = (value_count as u64)
        .checked_pow(horizon as u32)
        .ok_or(WorkshopError::ReportOverflow)?;
    let mut assignment: Vec<usize> = vec![0; horizon];
    let mut cells: Vec<u8> = vec![charge.values[0]; horizon];
    let mut corpus: Option<NodeId> = None;
    let mut paths: u64 = 0;
    loop {
        let payload = (charge.verdict)(&cells);
        let mut current = pool.intern(ANCHOR, Form::Terminal(payload));
        for step in (0..horizon).rev() {
            let value = pool.intern(
                ANCHOR,
                Form::Node {
                    level: Level(2 * step as u32 + 1),
                    arcs: [(cells[effective[step]], current)].into_iter().collect(),
                },
            );
            current = pool.intern(
                ANCHOR,
                Form::Node {
                    level: Level(2 * step as u32),
                    arcs: [(PRESENT, value)].into_iter().collect(),
                },
            );
        }
        corpus = Some(match corpus {
            None => current,
            Some(previous) => merge(&mut pool, &reading, &axis, previous, current),
        });
        paths += 1;
        let mut wrapped = true;
        for step in (0..horizon).rev() {
            if assignment[step] + 1 < value_count {
                assignment[step] += 1;
                cells[step] = charge.values[assignment[step]];
                wrapped = false;
                break;
            }
            assignment[step] = 0;
            cells[step] = charge.values[0];
        }
        if wrapped {
            break;
        }
    }
    let corpus = corpus.expect("the cube holds at least one assignment");
    debug_assert_eq!(paths, cube, "the odometer enumerates the cube exactly");

    // The triptych: the reachable corpus after the mark-and-sweep GC,
    // the explicit trie of the paths, the pool telemetry.
    let stats = pool.gc(&[corpus]);
    let metrics = pool.metrics();
    let universe = value_count as u64;
    let mut unfolded = universe.checked_pow(horizon as u32).ok_or(WorkshopError::ReportOverflow)?;
    for step in 0..horizon as u32 {
        let below = universe.checked_pow(step).ok_or(WorkshopError::ReportOverflow)?;
        let above = universe.checked_pow(step + 1).ok_or(WorkshopError::ReportOverflow)?;
        unfolded = unfolded.checked_add(below).ok_or(WorkshopError::ReportOverflow)?;
        unfolded = unfolded.checked_add(above).ok_or(WorkshopError::ReportOverflow)?;
    }
    Ok(WorkshopReport {
        shared: stats.live,
        paths,
        unfolded,
        hits: metrics.shared,
        creations: metrics.creations,
        collected: stats.collected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::error::Error as _;

    /// A beacon request: three positions read in their natural order,
    /// both switches active, the horizon three.
    fn beacon_request() -> WorkshopRequest {
        WorkshopRequest {
            order: vec![0, 1, 2],
            collapse: true,
            default: true,
            anchor: CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 3),
        }
    }

    /// A beacon charge: the binary universe, the position 0 holding
    /// the value 1 - the smallest scenario the kernel reads.
    fn beacon_charge() -> WorkshopCharge<'static> {
        fn verdict(cells: &[u8]) -> bool {
            cells[0] == 1
        }
        WorkshopCharge { values: &[0, 1], verdict: &verdict }
    }

    #[test]
    fn the_empty_universe_crosses_typed() {
        fn trivially_true(_: &[u8]) -> bool {
            true
        }

        let request = beacon_request();
        let charge = WorkshopCharge { values: &[], verdict: &trivially_true };
        let error = run(&request, &charge).unwrap_err();
        assert_eq!(error, WorkshopError::EmptyUniverse);
        assert_eq!(error.to_string(), "the value universe of the workshop is empty");
        assert!(error.source().is_none());
    }

    #[test]
    fn the_duplicated_universe_crosses_typed() {
        fn trivially_true(_: &[u8]) -> bool {
            true
        }

        let request = beacon_request();
        let charge = WorkshopCharge { values: &[1, 0, 1], verdict: &trivially_true };
        let error = run(&request, &charge).unwrap_err();
        assert_eq!(error, WorkshopError::DuplicateValue(1));
        assert_eq!(error.to_string(), "the value universe spells 1 twice");
    }

    #[test]
    fn the_missing_horizon_crosses_typed() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.anchor = CompositeAnchor::new();
        assert_eq!(run(&request, &charge).unwrap_err(), WorkshopError::MissingHorizon);
    }

    #[test]
    fn the_non_positive_horizon_crosses_typed() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 0);
        assert_eq!(
            run(&request, &charge).unwrap_err(),
            WorkshopError::HorizonNotPositive(0)
        );
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), -3);
        assert_eq!(
            run(&request, &charge).unwrap_err(),
            WorkshopError::HorizonNotPositive(-3)
        );
    }

    #[test]
    fn the_unaddressable_horizon_crosses_typed() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 1 << 40);
        assert_eq!(
            run(&request, &charge).unwrap_err(),
            WorkshopError::HorizonNotAddressable(1 << 40)
        );
    }

    #[test]
    fn the_wrong_order_length_crosses_typed() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.order = vec![0, 1];
        assert_eq!(
            run(&request, &charge).unwrap_err(),
            WorkshopError::OrderLength { horizon: 3, got: 2 }
        );
    }

    #[test]
    fn the_non_permutation_order_crosses_typed() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.order = vec![0, 1, 1];
        assert_eq!(run(&request, &charge).unwrap_err(), WorkshopError::OrderNotPermutation);
        request.order = vec![0, 1, 7];
        assert_eq!(run(&request, &charge).unwrap_err(), WorkshopError::OrderNotPermutation);
    }

    #[test]
    fn the_beacon_pins_the_triptych() {
        let request = beacon_request();
        let charge = beacon_charge();
        let report = run(&request, &charge).unwrap();
        // Simulated first (the project convention), the pins: five
        // shared nodes (three presence nodes, the beacon value node,
        // the accept terminal - the reject side collapses away),
        // eight paths (the cube), twenty-nine unfolded.
        assert_eq!(report.shared, 5, "the beacon corpus");
        assert_eq!(report.paths, 8, "the cube of the binary universe");
        assert_eq!(report.unfolded, 29, "the explicit trie, leaves included");
        assert_eq!(report.creations, 34);
        assert_eq!(report.hits, 5);
        assert!(report.shared <= report.unfolded, "the panel invariant");
    }

    #[test]
    fn the_same_function_under_two_orders_keeps_the_beacon_triptych() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        let natural = run(&request, &charge).unwrap();
        request.order = vec![2, 1, 0];
        let reflected = run(&request, &charge).unwrap();
        assert_eq!(reflected.shared, natural.shared);
        assert_eq!(reflected.paths, natural.paths);
        assert_eq!(reflected.unfolded, natural.unfolded);
    }

    #[test]
    fn the_collapse_switch_executes_on_the_beacon() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.collapse = false;
        let report = run(&request, &charge).unwrap();
        // The transparent off keeps the unanimous forms: the beacon
        // corpus grows from five to twelve shared nodes.
        assert_eq!(report.shared, 12);
        assert_eq!(report.creations, 65);
        assert_eq!(report.hits, 15);
    }

    #[test]
    fn the_default_switch_is_subsumed_under_collapse_on_the_beacon() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        let active = run(&request, &charge).unwrap();
        request.default = false;
        let inactive = run(&request, &charge).unwrap();
        // A fully doomed chain collapses to the reject terminal
        // through the transparent's default-target rule before any
        // absorbed spelling could differ, so on the full-cube corpora
        // the default toggle moves nothing while the transparent is
        // active - the measured subsumption, disclosed in the report
        // of the issue, not a phantom control (the switch gates the
        // chain; the corpus of the golden threads never spells the
        // difference at collapse on).
        assert_eq!(inactive, active);
    }

    #[test]
    fn the_default_switch_executes_under_collapse_off_on_the_beacon() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        request.collapse = false;
        let default_on = run(&request, &charge).unwrap();
        request.default = false;
        let default_off = run(&request, &charge).unwrap();
        // The raw corpus keeps the absorbed spellings: the telemetry
        // moves (the shared count stays, the spelling differs).
        assert_eq!(default_off.shared, default_on.shared);
        assert_ne!(default_off.creations, default_on.creations);
        assert_ne!(default_off.hits, default_on.hits);
        assert_eq!(default_on.creations, 65);
        assert_eq!(default_off.creations, 72);
    }

    #[test]
    fn the_base_fragment_rotates_the_order() {
        let mut request = beacon_request();
        let charge = beacon_charge();
        let natural = run(&request, &charge).unwrap();
        request.anchor = request.anchor.clone().with(Fragment::new(BASE_FRAGMENT), 1);
        let rotated = run(&request, &charge).unwrap();
        // The rotation executes: the reading starts at position 1,
        // the pool load moves (thirty-four creations become
        // twenty-two, the hits five become eleven) while the
        // triptych stays - the beacon keeps its three presence nodes
        // under every reading. The window scenario of the bench pins
        // a rotation that moves the shared count itself.
        assert_eq!(rotated.shared, natural.shared);
        assert_eq!(rotated.paths, natural.paths);
        assert_eq!(rotated.creations, 22);
        assert_eq!(rotated.hits, 11);
    }
}
