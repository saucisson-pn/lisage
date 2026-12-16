//! The scenario lane of the write API (M5-2, issue #40): the mapping
//! from the typed web request to the core workshop kernel - the
//! charge (the value universe and the verdict of the scenario), the
//! reading request (the order, the switches, the anchor), and the
//! work guard.
//!
//! The sliding window is the first executable scenario: the window
//! configurations of the second golden thread, the legal language
//! `(in-flight | acknowledged)* free*` over the k window cells - the
//! settled run stays behind the base, out of the segment the panel
//! reads (docs/second-golden-thread-example-the-sliding-window-protocol.md,
//! section 3). The free cell is the designated default (D^def is
//! free, the golden thread's own designation), so it spells first in
//! the universe and the kernel's default designation reads it. The
//! philosophers scenario waits for the core to expose its builder
//! (the issue's own scope): the lane answers the typed
//! `scenario_not_executable`, never a stub run.
//!
//! The work guard: the kernel enumerates the full cube of
//! assignments (one word per assignment, the panel invariant of
//! #334), so the cube - not n alone - is the work. The route bounds
//! the enumerated cube; the time and memory caps stay carried typed
//! for the M6 executor's watchdogs (the budgets' own doc, M4-3). The
//! order comparison of the issue is the request's own controls: two
//! runs that differ in the base rotation or the switches are two
//! requests, the panel compares their reports.

use lisage_core::relative::{CompositeAnchor, Fragment};
use lisage_core::trace::TraceEvent;
use lisage_core::workshop::{run_traced, WorkshopCharge, WorkshopReport, WorkshopRequest};

use super::ApiError;
use super::workshop::{
    CompositeAnchor as WebCompositeAnchor, Encoding, Order, ScenarioName, WorkshopRunRequest,
};

/// The free cell: never sent, the designated default (D^def).
const FREE: u8 = 0;
/// The in-flight cell: sent, not acknowledged.
const IN_FLIGHT: u8 = 1;
/// The acknowledged cell: sent, the receiver has it.
const ACKNOWLEDGED: u8 = 2;

/// The window universe, the default first (the kernel reads the
/// designated default from the declared order).
const SLIDING_WINDOW_VALUES: &[u8] = &[FREE, IN_FLIGHT, ACKNOWLEDGED];

/// The work bound (M5-2): the enumerated cube is the kernel's work,
/// one word per assignment. Bounded here until the M6 executor's
/// watchdogs calibrate the budgets for real (the budget values stay
/// the provisional configuration they are).
pub const CUBE_BOUND: u64 = 16_384;

/// The base fragment: the rotation of the reading order (the
/// relative convention of M2-12). The kernel's own fragment names
/// are its private constants; the names are the contract, pinned by
/// the kernel's tests.
const BASE_FRAGMENT: &str = "base";
/// The horizon fragment: the n bound, injected by the lane, never
/// user-named (the panel never holds a size control the kernel would
/// ignore).
const HORIZON_FRAGMENT: &str = "horizon";

/// The sliding-window verdict: a legal window configuration, the
/// language `(in-flight | acknowledged)* free*` - once the window
/// frees, it stays free (the unsent future is the default).
pub fn sliding_window_verdict(cells: &[u8]) -> bool {
    let mut freed = false;
    for &cell in cells {
        if cell == FREE {
            freed = true;
        } else if freed {
            return false;
        }
    }
    true
}

/// The charge of the scenario, or the typed refusal (the philosophers
/// builder is not exposed yet).
pub fn charge(scenario: ScenarioName) -> Result<WorkshopCharge<'static>, ApiError> {
    match scenario {
        ScenarioName::SlidingWindow => Ok(WorkshopCharge {
            values: SLIDING_WINDOW_VALUES,
            verdict: &sliding_window_verdict,
        }),
        ScenarioName::Philosophers => Err(ApiError::NotExecutable(
            "the philosophers scenario waits for the core to expose its builder (issue #40)"
                .to_string(),
        )),
    }
}

/// Check the enumerated cube of the request against the work bound:
/// the cube is the work, `|values|^n` words.
pub fn check_scenario_cube(request: &WorkshopRunRequest) -> Result<(), ApiError> {
    let values = match request.scenario {
        ScenarioName::SlidingWindow => SLIDING_WINDOW_VALUES.len() as u64,
        ScenarioName::Philosophers => 2,
    };
    let cube = values.checked_pow(request.n).ok_or_else(|| {
        ApiError::BudgetExceeded(format!("the cube of {values}^{} overflows", request.n))
    })?;
    if cube > CUBE_BOUND {
        return Err(ApiError::BudgetExceeded(format!(
            "the enumerated cube {cube} exceeds the work bound {CUBE_BOUND}"
        )));
    }
    Ok(())
}

/// The core reading request derived from the typed web request: the
/// positional order over n, the two switches, the anchor. The
/// horizon fragment is the n bound - injected, never user-named. The
/// encoding axis owns the rotation: the absolute reading pins it to
/// zero (and refuses a named anchor, no phantom control), the
/// relative reading rotates by the anchor's base fragment (the
/// relative convention of M2-12) - both spellings execute.
pub fn reading_request(request: &WorkshopRunRequest) -> Result<WorkshopRequest, ApiError> {
    let order = match request.order {
        Order::Positional => (0..request.n).collect(),
    };
    let rotation = match (&request.encoding, &request.composite_anchor) {
        (Encoding::Absolute, Some(_)) => {
            return Err(ApiError::Invalid(
                "the absolute reading pins the rotation: name no composite anchor (the anchor is the relative convention)"
                    .to_string(),
            ));
        }
        (Encoding::Absolute, None) => 0,
        (Encoding::Relative, Some(raw)) => anchor_rotation(raw)?,
        (Encoding::Relative, None) => 0,
    };
    let mut anchor =
        CompositeAnchor::new().with(Fragment::new(HORIZON_FRAGMENT), i64::from(request.n));
    if rotation != 0 {
        anchor = anchor.with(Fragment::new(BASE_FRAGMENT), rotation);
    }
    Ok(WorkshopRequest {
        order,
        collapse: request.switches.collapse_absent,
        default: request.switches.generalized_default,
        anchor,
    })
}

/// The anchor grammar: exactly one `fragment+shift` pair, the
/// fragment `base`, the shift a decimal integer (`base+1`, `base+-2`).
/// The horizon fragment is reserved to n.
fn anchor_rotation(raw: &WebCompositeAnchor) -> Result<i64, ApiError> {
    let raw = raw.0.as_str();
    if raw.is_empty() {
        return Err(ApiError::Invalid(
            "the composite anchor is empty: base+shift (one pair)".to_string(),
        ));
    }
    let mut pairs = raw.split(',');
    let pair = pairs.next().expect("a non-empty string holds one pair");
    if pairs.next().is_some() {
        return Err(ApiError::Invalid(
            "the composite anchor holds more than one pair: base is the one named fragment"
                .to_string(),
        ));
    }
    let (name, shift) = pair
        .split_once('+')
        .ok_or_else(|| {
            ApiError::Invalid(format!("the anchor pair {pair:?} is not fragment+shift"))
        })?;
    if name != BASE_FRAGMENT {
        return Err(ApiError::Invalid(format!(
            "the anchor fragment {name:?} is not {BASE_FRAGMENT:?}: the horizon fragment is reserved to n, no other fragment is named"
        )));
    }
    shift
        .parse::<i64>()
        .map_err(|_| ApiError::Invalid(format!("the anchor shift {shift:?} is not an integer")))
}

/// Run the request: the charge, the reading, the narrated execution
/// (the trace the reader replays and renders).
pub fn run(request: &WorkshopRunRequest) -> Result<(WorkshopReport, Vec<TraceEvent>), ApiError> {
    let charge = charge(request.scenario)?;
    let reading = reading_request(request)?;
    run_traced(&reading, &charge).map_err(|error| ApiError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::workshop::{Switches, WORKSHOP_SCHEMA_VERSION};

    fn request(n: u32, encoding: Encoding, anchor: Option<&str>) -> WorkshopRunRequest {
        WorkshopRunRequest {
            schema_version: WORKSHOP_SCHEMA_VERSION,
            scenario: ScenarioName::SlidingWindow,
            n,
            order: Order::Positional,
            encoding,
            switches: Switches {
                collapse_absent: true,
                generalized_default: true,
            },
            composite_anchor: anchor.map(|raw| WebCompositeAnchor(raw.to_string())),
        }
    }

    #[test]
    fn the_window_language_is_the_legal_configuration() {
        assert!(sliding_window_verdict(&[IN_FLIGHT, FREE, FREE]));
        assert!(sliding_window_verdict(&[ACKNOWLEDGED, IN_FLIGHT, FREE]));
        assert!(sliding_window_verdict(&[FREE, FREE, FREE]));
        assert!(!sliding_window_verdict(&[FREE, IN_FLIGHT, FREE]));
        assert!(!sliding_window_verdict(&[IN_FLIGHT, FREE, ACKNOWLEDGED]));
    }

    #[test]
    fn the_window_folds_to_its_typing() {
        // n = 4: the corpus of the legal windows folds far below its
        // explicit trie (81 words, the cube), the panel invariant
        // shared <= unfolded holds.
        let (report, events) = run(&request(4, Encoding::Relative, None)).expect("the run");
        assert_eq!(report.paths, 81, "the cube of the ternary universe");
        assert!(report.shared < report.unfolded, "the folding executes");
        // The S channel completes: one synthesized per visit exit,
        // one per word.
        let exits = events
            .iter()
            .filter(|event| matches!(event, TraceEvent::VisitExit { .. }))
            .count();
        let synthesized = events
            .iter()
            .filter(|event| matches!(event, TraceEvent::Synthesized { .. }))
            .count();
        assert_eq!(exits, 81);
        assert_eq!(synthesized, 81);
    }

    #[test]
    fn the_cube_guard_refuses_typed() {
        assert!(check_scenario_cube(&request(8, Encoding::Relative, None)).is_ok());
        assert!(matches!(
            check_scenario_cube(&request(9, Encoding::Relative, None)),
            Err(ApiError::BudgetExceeded(_))
        ));
    }

    #[test]
    fn the_anchor_grammar_is_strict() {
        // The legal pair, and its rotation executes: the base fragment
        // is on the anchor (no phantom control).
        let rotated = reading_request(&request(4, Encoding::Relative, Some("base+1")))
            .expect("the rotated reading");
        assert_eq!(
            rotated.anchor.shift(&Fragment::new(BASE_FRAGMENT)),
            1,
            "the base fragment executes"
        );
        // The absolute reading pins the rotation.
        assert!(matches!(
            reading_request(&request(4, Encoding::Absolute, Some("base+1"))),
            Err(ApiError::Invalid(_))
        ));
        // No phantom fragment, no free-form text.
        for raw in ["", "horizon+1", "offset+1", "base+1,base+2", "base", "base+x"] {
            assert!(
                matches!(
                    reading_request(&request(4, Encoding::Relative, Some(raw))),
                    Err(ApiError::Invalid(_))
                ),
                "the anchor {raw:?} refuses"
            );
        }
        // base+0 is the neutral rotation: the plain anchor.
        assert_eq!(
            reading_request(&request(4, Encoding::Relative, Some("base+0")))
                .expect("the neutral anchor"),
            reading_request(&request(4, Encoding::Relative, None)).expect("the plain anchor")
        );
    }
}
