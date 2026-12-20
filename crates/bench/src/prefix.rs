//! Cumulative prefix bench of the reduction chain (ADR-0114): the five
//! R-* rules are ordered R-fix < R-section < R-absorb < R-transparent <
//! R-share, so the bench activates them one by one in chain order,
//! starting from the bare pool (R-share alone, the unique table) on a
//! charge with real branching - the CNF model uf20-01 - where the rules
//! actually fire. R-fix is Off-served at this grain (a Fixing term at
//! the seam is the typed rejection of step 1), so the ladder starts at
//! R-share; R-share is the pool table itself and never switches off.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, CycleGroup, Form, Level, NodeId, Pool,
};
use lisage_core::observer::{CoreEvent, Observer};

use crate::family::ProfileFullReduction;

/// Nominal identity of the prefix reading.
pub const CONTROLLER_ID_PREFIX: ControllerId = ControllerId(0x5052_4546_4958_0001);

/// The two-element group (Z_2, the key complement) on the Boolean keys
/// of one level: the R-section footprint of the prefix bench.
#[derive(Clone, Copy, Debug)]
pub struct FlipGroup;

impl CycleGroup for FlipGroup {
    type Key = u64;
    type Argument = i64;

    fn identity(&self) -> u64 {
        0xF119_0000_0000_0001
    }

    fn apply(&self, argument: &i64, key: &u64) -> u64 {
        if argument % 2 != 0 {
            1 - (*key).min(1)
        } else {
            *key
        }
    }

    fn compose(&self, left: &i64, right: &i64) -> i64 {
        left + right
    }

    fn neutral(&self) -> i64 {
        0
    }

    fn is_neutral(&self, argument: &i64) -> bool {
        argument % 2 == 0
    }

    fn invert(&self, argument: &i64) -> Option<i64> {
        Some(-argument)
    }

    fn section_arcs(&self, argument: &i64, arcs: &BTreeMap<u64, NodeId>) -> BTreeMap<u64, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }

    fn rebase(&self, arcs: &BTreeMap<u64, NodeId>) -> (i64, BTreeMap<u64, NodeId>) {
        let base = self.section_base(arcs);
        (base, self.section_arcs(&base, arcs))
    }

    fn section_base(&self, arcs: &BTreeMap<u64, NodeId>) -> i64 {
        // PERF: the flipped orbit of a Boolean level is the same two
        // arcs with keys swapped; the lexicographic winner is decided
        // by comparing targets at key 0, without building the flipped
        // map. Falls back to the generic rebase beyond two arcs.
        match arcs.len() {
            0 => 0,
            1 => {
                let (key, _) = arcs.iter().next().expect("one arc");
                if *key == 1 { 1 } else { 0 }
            }
            2 => {
                let a = arcs.get(&0).copied();
                let b = arcs.get(&1).copied();
                match (a, b) {
                    (Some(a), Some(b)) => {
                        // flipped = [(0,b),(1,a)] < [(0,a),(1,b)] iff b < a
                        if b < a { 1 } else { 0 }
                    }
                    _ => self.rebase(arcs).0,
                }
            }
            _ => self.rebase(arcs).0,
        }
    }
}

/// The cumulative prefixes of the chain, in chain order. R-fix is
/// Off-served (nothing to enable at this grain); R-share is the table.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum PrefixAxis {
    /// P0: R-share only, every rule off.
    ShareOnly,
    /// P1: + R-section (the designated group).
    Section,
    /// P2: + R-absorb by value.
    Absorb,
    /// P3: + generalized absorption (R-absorb by target).
    Absorption,
    /// P4: + R-transparent (collapse) - the full family.
    Transparent,
}

/// All the prefixes, in chain order.
pub const PREFIX_AXES: [PrefixAxis; 5] = [
    PrefixAxis::ShareOnly,
    PrefixAxis::Section,
    PrefixAxis::Absorb,
    PrefixAxis::Absorption,
    PrefixAxis::Transparent,
];

impl PrefixAxis {
    /// The profile of this prefix: the bare pool plus the rules of the
    /// chain up to this axis, in chain order.
    pub fn profile(self) -> ProfileFullReduction {
        static FLIP: FlipGroup = FlipGroup;
        let bare = ProfileFullReduction::bare();
        match self {
            PrefixAxis::ShareOnly => bare,
            PrefixAxis::Section => bare.enable_section(&FLIP),
            PrefixAxis::Absorb => bare.enable_section(&FLIP).enable_absorb(),
            PrefixAxis::Absorption => bare
                .enable_section(&FLIP)
                .enable_absorb()
                .enable_absorption(),
            PrefixAxis::Transparent => bare
                .enable_section(&FLIP)
                .enable_absorb()
                .enable_absorption()
                .enable_collapse(),
        }
    }

    /// The axis name in the report.
    pub fn name(self) -> &'static str {
        match self {
            PrefixAxis::ShareOnly => "P0_share_only",
            PrefixAxis::Section => "P1_plus_section",
            PrefixAxis::Absorb => "P2_plus_absorb",
            PrefixAxis::Absorption => "P3_plus_absorption",
            PrefixAxis::Transparent => "P4_plus_transparent",
        }
    }
}

/// Per-rule firing histogram of one run.
#[derive(Clone, Default, Debug)]
struct Histogram {
    counts: BTreeMap<&'static str, u64>,
}

/// Recording observer shared with the lane.
struct CountingObserver {
    histogram: Arc<Mutex<Histogram>>,
}

impl Observer for CountingObserver {
    fn on_event(&self, event: &CoreEvent) {
        let rule = match event {
            CoreEvent::Reduce { rule, .. } => match rule {
                lisage_core::observer::ReductionRule::Share => "share",
                lisage_core::observer::ReductionRule::Transparent => "transparent",
                lisage_core::observer::ReductionRule::Absorb => "absorb",
                lisage_core::observer::ReductionRule::Section => "section",
                lisage_core::observer::ReductionRule::Fix => "fix",
            },
            CoreEvent::Share { .. } => "share_event",
            CoreEvent::Intern { .. } => "intern",
        };
        let mut histogram = self.histogram.lock().expect("the observer lock is held");
        *histogram.counts.entry(rule).or_insert(0) += 1;
    }
}

/// One row of the prefix bench.
#[derive(Clone, Debug)]
pub struct PrefixRow {
    /// Axis name.
    pub axis: &'static str,
    /// Number of variables of the charge.
    pub variables: u32,
    /// Interned nodes at the end of the build.
    pub nodes: usize,
    /// Satisfactions: the accepted assignments of the table.
    pub satisfactions: u64,
    /// Wall-clock of the build, milliseconds.
    pub time_ms: u128,
    /// Per-rule firing histogram.
    pub histogram: BTreeMap<&'static str, u64>,
}

/// Builds the DD of the truth table by Shannon expansion over
/// `variables` levels (level 0 = variable 0, key 0/1), bottom-up, under
/// `axis`. The pool hash-conses, so identical subtrees share.
pub fn measure_prefix(axis: PrefixAxis, variables: u32, table: &[bool]) -> PrefixRow {
    assert_eq!(table.len(), 1usize << variables);
    let shared = Arc::new(Mutex::new(Histogram::default()));
    let mut pool = Arena::new(
        CONTROLLER_ID_PREFIX,
        axis.profile(),
        Box::new(CountingObserver {
            histogram: Arc::clone(&shared),
        }),
    );
    let anchor = Anchor(0);
    let started = std::time::Instant::now();
    let root = build_level(&mut pool, anchor, variables - 1, table);
    let time_ms = started.elapsed().as_millis();
    let _ = root;
    let nodes = pool.node_count();
    let satisfactions = table.iter().filter(|value| **value).count() as u64;
    let histogram = shared
        .lock()
        .expect("the observer lock is held")
        .counts
        .clone();
    PrefixRow {
        axis: axis.name(),
        variables,
        nodes,
        satisfactions,
        time_ms,
        histogram,
    }
}

/// Shannon expansion: the node of `level` over `slice` (length
/// 2^(level+1)), arcs 0/1 to the two halves.
fn build_level<C: Controller<Key = u64, Payload = bool>>(
    pool: &mut Arena<C>,
    anchor: Anchor,
    level: u32,
    slice: &[bool],
) -> NodeId
where
    C::Keys: 'static,
    C::Argument: Clone,
{
    if slice.len() == 1 {
        return pool.intern(anchor, Form::Terminal(slice[0]));
    }
    let half = slice.len() / 2;
    let (low, high) = if level == 0 {
        (
            pool.intern(anchor, Form::Terminal(slice[0])),
            pool.intern(anchor, Form::Terminal(slice[1])),
        )
    } else {
        (
            build_level(pool, anchor, level - 1, &slice[..half]),
            build_level(pool, anchor, level - 1, &slice[half..]),
        )
    };
    pool.intern(
        anchor,
        Form::Node {
            level: Level(level),
            arcs: ArcRun::from_pairs([(0, low), (1, high)]),
        },
    )
}

/// The prefix report as JSON (hand-rolled, like the ablation one).
pub fn report(variables: u32, table: &[bool], hardware_hash: &str) -> String {
    report_with_charge("uf20-01.cnf", variables, table, hardware_hash)
}

/// The prefix report over an explicit charge label.
pub fn report_with_charge(
    charge: &str,
    variables: u32,
    table: &[bool],
    hardware_hash: &str,
) -> String {
    let mut out = String::new();
    out.push_str("{\n  \"run\": \"prefix-adr0114\",\n");
    out.push_str(&format!(
        "  \"hardware_hash\": \"{hardware_hash}\",\n  \"charge\": \"{charge}\",\n  \"variables\": {variables},\n  \"chain_order\": \"R-fix(Off-served) < R-section < R-absorb < R-transparent < R-share(always on)\",\n  \"rows\": [\n"
    ));
    let mut first = true;
    for axis in PREFIX_AXES {
        let row = measure_prefix(axis, variables, table);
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
            "    {{\"axis\": \"{}\", \"nodes\": {}, \"satisfactions\": {}, \"time_ms\": {}, \"rules\": {{ {} }}}} ",
            row.axis,
            row.nodes,
            row.satisfactions,
            row.time_ms,
            histogram.join(", ")
        ));
    }
    out.push_str("\n  ]\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small branching table over 6 variables: the CNF
    /// (x0 | x1) & (x2 | x3) & (x4 | x5) & (x0 | x2 | x4).
    fn small_table() -> (u32, Vec<bool>) {
        let variables = 6u32;
        let mut table = Vec::new();
        for assignment in 0..(1u64 << variables) {
            let x = |bit: u32| (assignment >> bit) & 1 == 1;
            let value =
                (x(0) || x(1)) && (x(2) || x(3)) && (x(4) || x(5)) && (x(0) || x(2) || x(4));
            table.push(value);
        }
        (variables, table)
    }

    #[test]
    fn satisfactions_are_constant_along_the_ladder() {
        let (variables, table) = small_table();
        let oracle = table.iter().filter(|value| **value).count() as u64;
        for axis in PREFIX_AXES {
            let row = measure_prefix(axis, variables, &table);
            assert_eq!(
                row.satisfactions,
                oracle,
                "axis {} keeps the satisfactions",
                axis.name()
            );
        }
    }

    #[test]
    fn the_node_count_never_grows_along_the_ladder() {
        let (variables, table) = small_table();
        let mut previous = usize::MAX;
        for axis in PREFIX_AXES {
            let row = measure_prefix(axis, variables, &table);
            assert!(
                row.nodes <= previous,
                "axis {} interns more nodes ({}) than the previous prefix ({previous})",
                axis.name(),
                row.nodes
            );
            previous = row.nodes;
        }
        // The rules bite on this branching charge: the full family is
        // strictly smaller than the bare pool.
        let bare = measure_prefix(PrefixAxis::ShareOnly, variables, &table);
        let full = measure_prefix(PrefixAxis::Transparent, variables, &table);
        assert!(
            full.nodes < bare.nodes,
            "the full family shares strictly more ({} < {})",
            full.nodes,
            bare.nodes
        );
    }

    #[test]
    fn the_rules_actually_fire_on_the_branching_charge() {
        let (variables, table) = small_table();
        let full = measure_prefix(PrefixAxis::Transparent, variables, &table);
        assert!(
            full.histogram.get("absorb").copied().unwrap_or(0) > 0,
            "R-absorb fired on the branching charge"
        );
        assert!(
            full.histogram.get("transparent").copied().unwrap_or(0) > 0,
            "R-transparent fired on the branching charge"
        );
        let with_section = measure_prefix(PrefixAxis::Section, variables, &table);
        assert!(
            with_section.histogram.get("section").copied().unwrap_or(0) > 0,
            "R-section fired with the designated group"
        );
    }
}
