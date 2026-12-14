//! The workshop kernel (M2-14, issue #26): the didactic bench of the
//! rebuild - one request runs a whole scenario through the real pool
//! and returns the triptych the panel displays. The API shape follows
//! the WEB issues #332 and #334 of the original backlog: a typed
//! request - order, reductions (collapse, default), composite anchor -
//! where R-share is never a switch but the measured half (the hits of
//! the unique table); a report - shared, paths, unfolded - under the
//! panel invariant shared <= unfolded; and no phantom control: every
//! exposed control executes. The typed boundary crosses the malformed
//! requests as values (ADR-0103, decision 6). The original never
//! delivered the fragment - its #332 and #334 are backlog issues of a
//! Python project, not code; this is a new delivery.

use crate::relative::CompositeAnchor;
use crate::relative::Fragment;

/// Name of the anchor fragment carrying the horizon: the size the
/// kernel executes, absent from the request's other fields (the panel
/// never holds a size control the API would ignore).
const HORIZON_FRAGMENT: &str = "horizon";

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
                write!(
                    formatter,
                    "the horizon {horizon} does not address its levels"
                )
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
                write!(
                    formatter,
                    "the cube of the horizon overflows the report counters"
                )
            }
        }
    }
}

impl std::error::Error for WorkshopError {}

/// The validated reading of a workshop request: the horizon bounding
/// the enumerated cube and the cube's cardinality, both checked
/// against the report counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ValidatedReading {
    /// The horizon: the number of positions read, bounding the cube.
    pub horizon: usize,
    /// The cube: one assignment per cell of the odometer, checked
    /// against the report counters.
    pub cube: u64,
}

/// The universe half of the typed boundary: the value error of a
/// malformed universe - empty, or spelling one value twice - as a
/// value, `None` when the universe is sound.
fn universe_error(values: &[u8]) -> Option<WorkshopError> {
    if values.is_empty() {
        return Some(WorkshopError::EmptyUniverse);
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted
        .windows(2)
        .find(|pair| pair[0] == pair[1])
        .map(|pair| WorkshopError::DuplicateValue(pair[0]))
}

/// The horizon half of the typed boundary: the horizon fragment of
/// the anchor read as a positive, addressable size.
fn horizon_of(request: &WorkshopRequest) -> Result<usize, WorkshopError> {
    let horizon_fragment = Fragment::new(HORIZON_FRAGMENT);
    if !request
        .anchor
        .fragments()
        .any(|(fragment, _)| fragment.name() == HORIZON_FRAGMENT)
    {
        return Err(WorkshopError::MissingHorizon);
    }
    let horizon = request.anchor.shift(&horizon_fragment);
    if horizon <= 0 {
        return Err(WorkshopError::HorizonNotPositive(horizon));
    }
    if horizon > i64::from(u32::MAX / 2) {
        return Err(WorkshopError::HorizonNotAddressable(horizon));
    }
    Ok(horizon as usize)
}

/// Validates the typed boundary of the workshop (ADR-0103, decision
/// 6): a malformed request crosses as a value - an empty or
/// duplicated universe, a missing, non-positive or unaddressable
/// horizon, a wrong order length, a non-permutation order, a cube
/// overflowing the report counters.
pub fn validate(
    request: &WorkshopRequest,
    values: &[u8],
) -> Result<ValidatedReading, WorkshopError> {
    if let Some(error) = universe_error(values) {
        return Err(error);
    }
    let horizon = horizon_of(request)?;
    if request.order.len() != horizon {
        return Err(WorkshopError::OrderLength {
            horizon,
            got: request.order.len(),
        });
    }
    let mut seen = vec![false; horizon];
    for position in &request.order {
        let index = usize::try_from(*position).map_err(|_| WorkshopError::OrderNotPermutation)?;
        match seen.get_mut(index) {
            Some(flag) if !*flag => *flag = true,
            _ => return Err(WorkshopError::OrderNotPermutation),
        }
    }
    let cube = (values.len() as u64)
        .checked_pow(horizon as u32)
        .ok_or(WorkshopError::ReportOverflow)?;
    Ok(ValidatedReading { horizon, cube })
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

    /// The binary universe of the beacon scenario.
    const BEACON_VALUES: &[u8] = &[0, 1];

    #[test]
    fn the_empty_universe_crosses_typed() {
        let request = beacon_request();
        let error = validate(&request, &[]).unwrap_err();
        assert_eq!(error, WorkshopError::EmptyUniverse);
        assert_eq!(
            error.to_string(),
            "the value universe of the workshop is empty"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn the_duplicated_universe_crosses_typed() {
        let request = beacon_request();
        let error = validate(&request, &[1, 0, 1]).unwrap_err();
        assert_eq!(error, WorkshopError::DuplicateValue(1));
        assert_eq!(error.to_string(), "the value universe spells 1 twice");
    }

    #[test]
    fn the_missing_horizon_crosses_typed() {
        let mut request = beacon_request();
        request.anchor = CompositeAnchor::new();
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::MissingHorizon
        );
    }

    #[test]
    fn the_non_positive_horizon_crosses_typed() {
        let mut request = beacon_request();
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 0);
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::HorizonNotPositive(0)
        );
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), -3);
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::HorizonNotPositive(-3)
        );
    }

    #[test]
    fn the_unaddressable_horizon_crosses_typed() {
        let mut request = beacon_request();
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 1 << 40);
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::HorizonNotAddressable(1 << 40)
        );
    }

    #[test]
    fn the_wrong_order_length_crosses_typed() {
        let mut request = beacon_request();
        request.order = vec![0, 1];
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::OrderLength { horizon: 3, got: 2 }
        );
    }

    #[test]
    fn the_non_permutation_order_crosses_typed() {
        let mut request = beacon_request();
        request.order = vec![0, 1, 1];
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::OrderNotPermutation
        );
        request.order = vec![0, 1, 7];
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::OrderNotPermutation
        );
    }

    #[test]
    fn the_overflowing_cube_crosses_typed() {
        let mut request = beacon_request();
        request.anchor = CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), 64);
        request.order = (0..64).collect();
        assert_eq!(
            validate(&request, BEACON_VALUES).unwrap_err(),
            WorkshopError::ReportOverflow
        );
    }

    #[test]
    fn the_beacon_request_validates_to_its_cube() {
        let request = beacon_request();
        let validated = validate(&request, BEACON_VALUES).unwrap();
        assert_eq!(validated.horizon, 3);
        assert_eq!(validated.cube, 8);
    }
}
