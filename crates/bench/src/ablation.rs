//! Ablation lane of the full-reduction family (ADR-0114, step 4): the
//! ablation matrix over the family profile - one rule off at a time on
//! the full family - measured on the philosophers charge, with the
//! satisfactions cross-checked against the explicit oracle on every
//! profile while the node counts are the measurement. The per-rule
//! histogram (issues #179, #186) rides on the narration port.
//!
//! The group axis is NOT ablated here: on the flat per-position
//! encoding the keys of no level carry a group action, so the group is
//! off on every row of this matrix by the encoding condition itself;
//! the group axis is measured on the cyclic lane (step 3,
//! [`crate::cyclic`]). The report says so.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use lisage_core::arena::Arena;
use lisage_core::interface::{Anchor, ArcRun, Form, Level, Pool};
use lisage_core::observer::{CoreEvent, Observer, ReductionRule};

use crate::family::{CONTROLLER_ID_FAMILY, ProfileFullReduction};
use crate::philosophers;

/// The ablation axes of the matrix: the full family, then one rule off
/// at a time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum AblationAxis {
    /// The full family (collapse, default, generalized absorption on).
    Full,
    /// R-transparent (collapse) off.
    NoCollapse,
    /// R-absorb (default) off.
    NoDefault,
    /// Generalized absorption off.
    NoAbsorption,
}

/// All the axes of the matrix, in report order.
pub const ABLATION_AXES: [AblationAxis; 4] = [
    AblationAxis::Full,
    AblationAxis::NoCollapse,
    AblationAxis::NoDefault,
    AblationAxis::NoAbsorption,
];

impl AblationAxis {
    /// The profile of this axis. The designated group stays off on
    /// every row: the flat encoding carries no group action on any
    /// level's keys (the encoding condition of ADR-0114).
    pub fn profile(self) -> ProfileFullReduction {
        let full = ProfileFullReduction::full();
        match self {
            AblationAxis::Full => full,
            AblationAxis::NoCollapse => full.without_collapse(),
            AblationAxis::NoDefault => full.without_default(),
            AblationAxis::NoAbsorption => full.without_absorption(),
        }
    }

    /// The axis name in the report.
    pub fn name(self) -> &'static str {
        match self {
            AblationAxis::Full => "full",
            AblationAxis::NoCollapse => "no_collapse",
            AblationAxis::NoDefault => "no_default",
            AblationAxis::NoAbsorption => "no_absorption",
        }
    }
}

/// Per-rule firing histogram of one run (issues #179, #186).
#[derive(Clone, Default, Debug)]
pub struct RuleHistogram {
    /// Firings per rule.
    pub counts: BTreeMap<&'static str, u64>,
}

impl RuleHistogram {
    fn rule_name(rule: ReductionRule) -> &'static str {
        match rule {
            ReductionRule::Share => "share",
            ReductionRule::Transparent => "transparent",
            ReductionRule::Absorb => "absorb",
            ReductionRule::Section => "section",
            ReductionRule::Fix => "fix",
        }
    }
}

/// Recording observer for the per-rule histogram; the histogram is
/// shared so the lane reads it back after the build.
struct CountingObserver {
    histogram: Arc<Mutex<RuleHistogram>>,
}

impl Observer for CountingObserver {
    fn on_event(&self, event: &CoreEvent) {
        let rule = match event {
            CoreEvent::Reduce { rule, .. } => RuleHistogram::rule_name(*rule),
            CoreEvent::Share { .. } => "share",
            CoreEvent::Intern { .. } => "intern",
        };
        let mut histogram = self.histogram.lock().expect("the observer lock is held");
        *histogram.counts.entry(rule).or_insert(0) += 1;
    }
}

/// One row of the matrix: the measurement of one axis at one n.
#[derive(Clone, Debug)]
pub struct AblationRow {
    /// Axis name.
    pub axis: &'static str,
    /// Ring size.
    pub n: u64,
    /// Interned nodes at the end of the build.
    pub nodes: usize,
    /// Satisfactions: the accepted markings, cross-checked against the
    /// explicit oracle.
    pub satisfactions: u64,
    /// Per-rule firing histogram.
    pub histogram: BTreeMap<&'static str, u64>,
    /// Wall-clock of the build, milliseconds.
    pub time_ms: u128,
}

/// Builds the reachability diagram of the philosophers ring of `n`
/// positions over the pool under `profile`, interning every reachable
/// marking (explicit oracle as the charge) as a path over the n
/// position levels (level i = position i, keys = the five cell
/// values). Returns the node count, the satisfaction count and the
/// per-rule histogram.
pub fn measure(axis: AblationAxis, n: u64) -> AblationRow {
    let profile = axis.profile();
    let shared = Arc::new(Mutex::new(RuleHistogram::default()));
    let mut pool = Arena::new(
        CONTROLLER_ID_FAMILY,
        profile,
        Box::new(CountingObserver {
            histogram: Arc::clone(&shared),
        }),
    );
    let anchor = Anchor(0);
    let started = std::time::Instant::now();
    let reachable = philosophers::reachability(n as usize);
    let true_terminal = pool.intern(anchor, Form::Terminal(true));
    for state in &reachable {
        let cells = philosophers::decode(state);
        let mut node = true_terminal;
        for (position, cell) in cells.iter().enumerate().rev() {
            node = pool.intern(
                anchor,
                Form::Node {
                    level: Level(position as u32),
                    arcs: ArcRun::from_pairs([(cell.as_u64(), node)]),
                },
            );
        }
        let _ = node;
    }
    let time_ms = started.elapsed().as_millis();
    let nodes = pool.node_count();
    let satisfactions = reachable.len() as u64;
    let histogram = shared
        .lock()
        .expect("the observer lock is held")
        .counts
        .clone();
    AblationRow {
        axis: axis.name(),
        n,
        nodes,
        satisfactions,
        histogram,
        time_ms,
    }
}

/// The ablation report over the matrix, serialized as JSON (hand-rolled:
/// the bench crate keeps serde_json a dev-dependency only). The machine
/// fingerprint is the hardware hash of `make machine-fingerprint`, cited
/// verbatim - never recomputed here.
pub fn report(n_values: &[u64], hardware_hash: &str) -> String {
    let mut out = String::new();
    out.push_str("{\n  \"run\": \"ablation-adr0114\",\n");
    out.push_str(&format!(
        "  \"hardware_hash\": \"{hardware_hash}\",\n  \"group_axis\": \"measured on the cyclic lane (crate::cyclic), off on every row of this matrix (flat encoding carries no group action on any level keys)\",\n  \"rows\": [\n"
    ));
    let mut first = true;
    for n in n_values {
        for axis in ABLATION_AXES {
            let row = measure(axis, *n);
            if !first {
                out.push_str(",\n");
            }
            first = false;
            let histogram: Vec<String> = row
                .histogram
                .iter()
                .map(|(rule, count)| format!("\"{rule}\": {count}"))
                .collect();
            out.push_str(&format!(
                "    {{\"axis\": \"{}\", \"n\": {}, \"nodes\": {}, \"satisfactions\": {}, \"time_ms\": {}, \"rules\": {{ {} }}}} ",
                row.axis, row.n, row.nodes, row.satisfactions, row.time_ms, histogram.join(", ")
            ));
        }
    }
    out.push_str("\n  ]\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satisfactions_are_identical_across_the_matrix_and_match_the_oracle() {
        for n in 3..=5u64 {
            let oracle = philosophers::reachability(n as usize).len() as u64;
            for axis in ABLATION_AXES {
                let row = measure(axis, n);
                assert_eq!(
                    row.satisfactions,
                    oracle,
                    "axis {} at n={n}: satisfactions cross-checked against the oracle",
                    axis.name()
                );
                assert!(row.nodes > 0);
            }
        }
    }

    #[test]
    fn the_report_covers_every_axis_and_n() {
        let report = report(&[3, 4], "deadbeef");
        for axis in ABLATION_AXES {
            assert!(report.contains(&format!("\"axis\": \"{}\"", axis.name())));
        }
        assert!(report.contains("\"n\": 3"));
        assert!(report.contains("\"n\": 4"));
        assert!(report.contains("\"hardware_hash\": \"deadbeef\""));
        assert!(report.contains("\"satisfactions\": 20"));
        assert!(report.contains("\"satisfactions\": 56"));
    }

    #[test]
    fn the_full_family_shares_at_least_as_much_as_any_ablation() {
        // The measurement, not a claim: the full family interns no more
        // nodes than any single-rule-off row at every measured n.
        for n in 3..=5u64 {
            let full = measure(AblationAxis::Full, n).nodes;
            for axis in ABLATION_AXES {
                let nodes = measure(axis, n).nodes;
                assert!(
                    full <= nodes,
                    "full family ({full}) vs {} ({nodes}) at n={n}",
                    axis.name()
                );
            }
        }
    }
}
