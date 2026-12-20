//! A faithful HSDD lane with the ahamez/libsdd semantics, inside one
//! engine (task C of the cyclic-lane track). Lane-local: the blind
//! pool is untouched (C6) - the SDD table is this module's own intern,
//! the TowerController/cycle.rs pattern.
//!
//! Data structure (libsdd `sdd/dd/definition.hh`, `sdd/dd/node.hh`):
//! a node lives at a vtree position; at a leaf its arcs carry flat
//! valuations (sets of values of the variable), at an internal node
//! hierarchical valuations (sub-SDDs over the left child's
//! variables). The count fold is libsdd's `count_combinations`
//! (`sdd/dd/count_combinations.hh`): flat arc contributes
//! size(valuation) * count(successor), hierarchical arc
//! count(valuation) * count(successor).
//!
//! Homomorphism subset (`sdd/hom/`): fix (least fixpoint by
//! evaluation until stable), sum, composition, and the cross-level
//! composition that touches a high and a low level at once - the wrap
//! of the ring, expressed in the reading, never structurally.
//!
//! Known limit (see the worklog correspondence table): libsdd's prime
//! normalization (compressed SDDs) and `hom::rewrite` are not
//! re-implemented; nodes are plain hash-consed forms.

use std::collections::{BTreeSet, HashMap};

/// Identity of an interned SDD node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HsddId(pub u64);

/// Arc valuation: flat (a set of values of a leaf variable) or
/// hierarchical (a sub-SDD over the left child's variables).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Valuation {
    /// Flat valuation: the set of values of the leaf variable.
    Flat(BTreeSet<u64>),
    /// Hierarchical valuation: a sub-SDD.
    Hier(HsddId),
}

/// One interned node. The arcs are normalized: sorted, deduplicated,
/// no arc to the zero terminal. No all-arcs-to-one collapse: the count
/// fold counts paths and keeps the flat valuations' multiplicity.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HsddNode {
    /// Terminal: zero (false) or one (true).
    Term(bool),
    /// A node over a set of variables (the leaves of its vtree
    /// position, in track order), with its normalized arcs.
    Node {
        /// The variables of the node's vtree position, in track order.
        vars: Vec<u64>,
        /// Normalized arcs (valuation, successor).
        arcs: Vec<(Valuation, HsddId)>,
    },
}

/// The SDD table: hash-consed nodes over a fixed vtree.
pub struct HsddTable {
    nodes: Vec<HsddNode>,
    by_form: HashMap<HsddNode, HsddId>,
    /// The variables of the lane, in order (the leaves of the vtree).
    pub variables: Vec<u64>,
}

impl HsddTable {
    /// New table over the given variables (in order).
    pub fn new(variables: Vec<u64>) -> Self {
        let mut table = HsddTable {
            nodes: Vec::new(),
            by_form: HashMap::new(),
            variables,
        };
        table.intern(HsddNode::Term(false));
        table.intern(HsddNode::Term(true));
        table
    }

    /// Intern a node with normalization (sorted, deduplicated arcs, no
    /// arc to zero, transparent collapse). Returns the canonical id.
    pub fn intern(&mut self, mut node: HsddNode) -> HsddId {
        if let HsddNode::Node { arcs, .. } = &mut node {
            arcs.retain(|(_, target)| *target != HsddId(0));
            arcs.sort_by_key(|(left, _)| valuation_key(left));
            arcs.dedup();
            if arcs.is_empty() {
                return HsddId(0);
            }
            // NOTE: no all-arcs-to-one collapse - count_combinations
            // counts paths, and libsdd keeps the path multiplicity of
            // flat valuations (that is what makes pnmc's counts exact).
        }
        if let Some(id) = self.by_form.get(&node) {
            return *id;
        }
        let id = HsddId(self.nodes.len() as u64);
        self.nodes.push(node.clone());
        self.by_form.insert(node, id);
        id
    }

    /// The zero terminal.
    pub fn zero(&self) -> HsddId {
        HsddId(0)
    }

    /// The one terminal.
    pub fn one(&self) -> HsddId {
        HsddId(1)
    }

    /// The form of an interned node.
    pub fn get(&self, id: HsddId) -> Option<&HsddNode> {
        self.nodes.get(id.0 as usize)
    }

    /// Number of interned nodes (the storage profile measure).
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether no nodes are interned, including the two terminals.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A flat node at the leaf of `variable`: one arc per value.
    pub fn flat(&mut self, variable: u64, value: u64) -> HsddId {
        let mut values = BTreeSet::new();
        values.insert(value);
        self.intern(HsddNode::Node {
            vars: vec![variable],
            arcs: vec![(Valuation::Flat(values), self.one())],
        })
    }
}

/// Sort key of a valuation.
fn valuation_key(valuation: &Valuation) -> (u8, Vec<u64>, u64) {
    match valuation {
        Valuation::Flat(values) => (0, values.iter().copied().collect(), 0),
        Valuation::Hier(id) => (1, Vec::new(), id.0),
    }
}

/// libsdd `count_combinations`: the structural count fold over the
/// hierarchy - walk the arcs and their value sets, memoized by node.
pub fn count_combinations(table: &HsddTable, id: HsddId) -> u128 {
    fn rec(table: &HsddTable, id: HsddId, memo: &mut HashMap<HsddId, u128>) -> u128 {
        if let Some(value) = memo.get(&id) {
            return *value;
        }
        let value = match table.get(id).expect("live node") {
            HsddNode::Term(false) => 0,
            HsddNode::Term(true) => 1,
            HsddNode::Node { arcs, .. } => {
                let mut total = 0u128;
                for (valuation, successor) in arcs {
                    let contribution = match valuation {
                        // Flat arc: size(valuation) * count(successor).
                        Valuation::Flat(values) => {
                            (values.len() as u128) * rec(table, *successor, memo)
                        }
                        // Hierarchical arc: count(valuation) * count(successor).
                        Valuation::Hier(sub) => {
                            rec(table, *sub, memo) * rec(table, *successor, memo)
                        }
                    };
                    total += contribution;
                }
                total
            }
        };
        memo.insert(id, value);
        value
    }
    let mut memo = HashMap::new();
    rec(table, id, &mut memo)
}

/// The homomorphism subset (libsdd `sdd/hom/`): identity, constant,
/// sum, composition, fixpoint - plus the cross-level composition.
#[derive(Clone, Debug)]
pub enum Hom {
    /// The identity homomorphism.
    Identity,
    /// A constant SDD.
    Constant(HsddId),
    /// Sum of two homomorphisms: (f + g)(x) = f(x) ∪ g(x).
    Sum(Box<Hom>, Box<Hom>),
    /// Composition: (f ∘ g)(x) = f(g(x)).
    Compose(Box<Hom>, Box<Hom>),
    /// Least fixpoint: apply until stable (libsdd fixpoint.hh).
    Fix(Box<Hom>),
    /// A local homomorphism (libsdd hom/local.hh): the image of the
    /// argument under a P/T transition (pre literals, post literals).
    Local {
        /// Pre literals (variable, value) the input must satisfy.
        pre: Vec<(u64, u64)>,
        /// Post literals (variable, value) the image carries.
        post: Vec<(u64, u64)>,
    },
}

/// Union of two SDDs over the same flat (linear) vtree - the BDD-style
/// Shannon fold on interned flat nodes.
pub fn union(table: &mut HsddTable, left: HsddId, right: HsddId) -> HsddId {
    fn rec(
        table: &mut HsddTable,
        left: HsddId,
        right: HsddId,
        memo: &mut HashMap<(HsddId, HsddId), HsddId>,
    ) -> HsddId {
        if left == right {
            return left;
        }
        if left == HsddId(0) {
            return right;
        }
        if right == HsddId(0) {
            return left;
        }
        if left == HsddId(1) || right == HsddId(1) {
            return HsddId(1);
        }
        if let Some(id) = memo.get(&(left, right)) {
            return *id;
        }
        let (
            HsddNode::Node {
                vars: vars_left,
                arcs: arcs_left,
            },
            HsddNode::Node {
                vars: vars_right,
                arcs: arcs_right,
            },
        ) = (
            table.get(left).unwrap().clone(),
            table.get(right).unwrap().clone(),
        )
        else {
            return HsddId(1);
        };
        debug_assert_eq!(vars_left, vars_right, "union over the same vtree position");
        // Merge the flat arcs value-wise: for each value, the union of
        // the successors; a value set is the union of the value sets
        // leading to a common successor.
        let mut by_value: HashMap<u64, (BTreeSet<u64>, HsddId)> = HashMap::new();
        for (valuation, successor) in arcs_left.iter().chain(arcs_right.iter()) {
            let Valuation::Flat(values) = valuation else {
                continue;
            };
            for value in values {
                let entry = by_value
                    .entry(*value)
                    .or_insert_with(|| (BTreeSet::new(), HsddId(0)));
                entry.1 = rec(table, entry.1, *successor, memo);
            }
        }
        // Rebuild the arcs: group successors by value set.
        let mut by_successor: HashMap<HsddId, BTreeSet<u64>> = HashMap::new();
        for (value, (_, successor)) in &by_value {
            by_successor.entry(*successor).or_default().insert(*value);
        }
        let arcs: Vec<(Valuation, HsddId)> = by_successor
            .into_iter()
            .map(|(successor, values)| (Valuation::Flat(values), successor))
            .collect();
        let id = table.intern(HsddNode::Node {
            vars: vars_left,
            arcs,
        });
        memo.insert((left, right), id);
        id
    }
    rec(table, left, right, &mut HashMap::new())
}

/// Conjoin a literal (variable = value) to an SDD, keeping total
/// assignments: at the variable's node only the arc of that value
/// survives; deeper nodes are rebuilt.
pub fn conjoin_literal(table: &mut HsddTable, x: HsddId, variable: u64, value: u64) -> HsddId {
    fn rec(
        table: &mut HsddTable,
        x: HsddId,
        variable: u64,
        value: u64,
        memo: &mut HashMap<(HsddId, u64, u64), HsddId>,
    ) -> HsddId {
        if x == HsddId(0) {
            return x;
        }
        if x == HsddId(1) {
            // Conjoining/forcing on the one terminal builds the literal's
            // node (total assignments are kept).
            return table.intern(HsddNode::Node {
                vars: vec![variable],
                arcs: vec![(Valuation::Flat([value].into_iter().collect()), HsddId(1))],
            });
        }
        let HsddNode::Node { vars, arcs } = table.get(x).unwrap().clone() else {
            return x;
        };
        if vars[0] == variable {
            // Keep only the arcs whose value set contains `value`.
            let mut successor = HsddId(0);
            for (valuation, target) in &arcs {
                let Valuation::Flat(values) = valuation else {
                    continue;
                };
                if values.contains(&value) {
                    successor = union(table, successor, *target);
                }
            }
            let id = table.intern(HsddNode::Node {
                vars,
                arcs: vec![(Valuation::Flat([value].into_iter().collect()), successor)],
            });
            memo.insert((x, variable, value), id);
            return id;
        }
        if let Some(id) = memo.get(&(x, variable, value)) {
            return *id;
        }
        let rebuilt: Vec<(Valuation, HsddId)> = arcs
            .into_iter()
            .map(|(valuation, target)| (valuation, rec(table, target, variable, value, memo)))
            .collect();
        let id = table.intern(HsddNode::Node {
            vars,
            arcs: rebuilt,
        });
        memo.insert((x, variable, value), id);
        id
    }
    rec(table, x, variable, value, &mut HashMap::new())
}

/// Relabel a variable to a constant value (the substitution of the
/// image): at the variable's node, all successors merge and the single
/// arc carries the new value. Total assignments are kept.
pub fn relabel(table: &mut HsddTable, x: HsddId, variable: u64, value: u64) -> HsddId {
    fn rec(
        table: &mut HsddTable,
        x: HsddId,
        variable: u64,
        value: u64,
        memo: &mut HashMap<(HsddId, u64, u64), HsddId>,
    ) -> HsddId {
        if x == HsddId(0) {
            return x;
        }
        if x == HsddId(1) {
            return table.intern(HsddNode::Node {
                vars: vec![variable],
                arcs: vec![(Valuation::Flat([value].into_iter().collect()), HsddId(1))],
            });
        }
        let HsddNode::Node { vars, arcs } = table.get(x).unwrap().clone() else {
            return x;
        };
        if vars[0] == variable {
            let mut successor = HsddId(0);
            for (_, target) in &arcs {
                successor = union(table, successor, *target);
            }
            let id = table.intern(HsddNode::Node {
                vars,
                arcs: vec![(Valuation::Flat([value].into_iter().collect()), successor)],
            });
            memo.insert((x, variable, value), id);
            return id;
        }
        if let Some(id) = memo.get(&(x, variable, value)) {
            return *id;
        }
        let rebuilt: Vec<(Valuation, HsddId)> = arcs
            .into_iter()
            .map(|(valuation, target)| (valuation, rec(table, target, variable, value, memo)))
            .collect();
        let id = table.intern(HsddNode::Node {
            vars,
            arcs: rebuilt,
        });
        memo.insert((x, variable, value), id);
        id
    }
    rec(table, x, variable, value, &mut HashMap::new())
}

/// Image of a set of markings under a P/T transition given by its pre
/// and post literals: y' = y with pre := 0 and post := 1, for every y in
/// the set satisfying the pre literals. Total assignments are kept.
pub fn image(
    table: &mut HsddTable,
    set: HsddId,
    pre: &[(u64, u64)],
    post: &[(u64, u64)],
) -> HsddId {
    let mut conditioned = set;
    for &(variable, value) in pre {
        conditioned = conjoin_literal(table, conditioned, variable, value);
    }
    if conditioned == HsddId(0) {
        return HsddId(0);
    }
    let mut moved = conditioned;
    for &(variable, _) in pre {
        moved = relabel(table, moved, variable, 0);
    }
    for &(variable, value) in post {
        moved = relabel(table, moved, variable, value);
    }
    moved
}

/// Evaluate a homomorphism on an SDD (libsdd hom evaluation).
pub fn eval_hom(table: &mut HsddTable, hom: &Hom, x: HsddId) -> HsddId {
    match hom {
        Hom::Identity => x,
        Hom::Constant(value) => *value,
        Hom::Sum(left, right) => {
            let left_value = eval_hom(table, left, x);
            let right_value = eval_hom(table, right, x);
            union(table, left_value, right_value)
        }
        Hom::Compose(left, right) => {
            let inner = eval_hom(table, right, x);
            eval_hom(table, left, inner)
        }
        Hom::Local { pre, post } => image(table, x, pre, post),
        Hom::Fix(inner) => {
            let mut previous = x;
            loop {
                let next = eval_hom(table, inner, previous);
                if next == previous {
                    return next;
                }
                previous = next;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The philosophers encoding with the shared forks at the enclosing
// level (the pnmc-style encoding): module i holds (thinking, hungry,
// eating, fork) at variables 4i..4i+3, module-major order. The wrap:
// take_forks_i / release_i touch fork_{i-1 mod n} - for i = 0 that is
// fork_{n-1}, the bottom variable of the order.
// ---------------------------------------------------------------------------

/// Variable of the thinking place of module i.
pub fn var_thinking(i: u64) -> u64 {
    4 * i
}
/// Variable of the hungry place of module i.
pub fn var_hungry(i: u64) -> u64 {
    4 * i + 1
}
/// Variable of the eating place of module i.
pub fn var_eating(i: u64) -> u64 {
    4 * i + 2
}
/// Variable of the fork place of module i.
pub fn var_fork(i: u64) -> u64 {
    4 * i + 3
}

/// The initial marking: every philosopher thinking, every fork free.
pub fn initial_marking(table: &mut HsddTable, n: u64) -> HsddId {
    let mut root = table.one();
    // Deepest variable first so the literal nodes chain correctly.
    for i in (0..n).rev() {
        root = conjoin_literal(table, root, var_fork(i), 1);
        root = conjoin_literal(table, root, var_eating(i), 0);
        root = conjoin_literal(table, root, var_hungry(i), 0);
        root = conjoin_literal(table, root, var_thinking(i), 1);
    }
    root
}

/// The three transitions of module i as local homomorphisms.
pub fn module_transitions(i: u64, n: u64) -> Vec<Hom> {
    let previous = (i + n - 1) % n;
    vec![
        Hom::Local {
            pre: vec![(var_thinking(i), 1)],
            post: vec![(var_hungry(i), 1), (var_thinking(i), 0)],
        },
        Hom::Local {
            pre: vec![
                (var_hungry(i), 1),
                (var_fork(i), 1),
                (var_fork(previous), 1),
            ],
            post: vec![
                (var_eating(i), 1),
                (var_hungry(i), 0),
                (var_fork(i), 0),
                (var_fork(previous), 0),
            ],
        },
        Hom::Local {
            pre: vec![(var_eating(i), 1)],
            post: vec![
                (var_thinking(i), 1),
                (var_fork(i), 1),
                (var_fork(previous), 1),
                (var_eating(i), 0),
            ],
        },
    ]
}

/// Reachability by homomorphism fixpoint, libsdd-style:
/// fix( init + sum of the transition images ). Returns the table (for
/// the storage profile) and the reachability SDD.
pub fn philosophers_reach_by_hom_fixpoint(n: u64) -> (HsddTable, HsddId) {
    let mut table = HsddTable::new((0..4 * n).collect());
    let initial = initial_marking(&mut table, n);
    let mut step = Hom::Constant(initial);
    for i in 0..n {
        for transition in module_transitions(i, n) {
            step = Hom::Sum(Box::new(step), Box::new(transition));
        }
    }
    let fixpoint = Hom::Fix(Box::new(step));
    let reach = eval_hom(&mut table, &fixpoint, initial);
    (table, reach)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_table_contains_two_terminals() {
        let table = HsddTable::new(vec![0]);
        assert_eq!(table.len(), 2);
        assert!(!table.is_empty());
    }

    /// count_combinations matches the flat counting on a tiny example:
    /// the full cube over 2 boolean variables counts 4.
    #[test]
    fn count_combinations_counts_the_flat_cube() {
        let mut table = HsddTable::new(vec![0, 1]);
        // x1 = (v0 = {0,1}) -> one ; x2 = (v1 = {0,1}) -> x1... build the
        // product: node over v0 with both values to the node over v1.
        let one = table.one();
        let inner = table.intern(HsddNode::Node {
            vars: vec![1],
            arcs: vec![(Valuation::Flat([0, 1].into_iter().collect()), one)],
        });
        let root = table.intern(HsddNode::Node {
            vars: vec![0],
            arcs: vec![(Valuation::Flat([0, 1].into_iter().collect()), inner)],
        });
        assert_eq!(count_combinations(&table, root), 4);
    }

    /// The hom fixpoint reaches a stable union: fix(sum(id, const one))
    /// over the one terminal is the one terminal.
    #[test]
    fn hom_fixpoint_is_stable() {
        let mut table = HsddTable::new(vec![0]);
        let one = table.one();
        let hom = Hom::Fix(Box::new(Hom::Sum(
            Box::new(Hom::Identity),
            Box::new(Hom::Constant(one)),
        )));
        assert_eq!(eval_hom(&mut table, &hom, one), one);
        let zero = table.zero();
        assert_eq!(eval_hom(&mut table, &hom, zero), one);
    }
}
