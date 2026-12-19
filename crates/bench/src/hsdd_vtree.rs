//! A real hierarchical SDD lane (the libsdd-hsdd structure), lane-local:
//! the blind pool and the kernel are untouched (C6 discipline).
//!
//! Data structure (libsdd `sdd/dd/definition.hh`): the vtree is a real
//! binary tree over the variables - for the philosophers, one leaf per
//! variable (pc_i = 2i, fork_i = 2i+1), cells (pc_i, fork_i) grouped,
//! then a balanced tree over the cells. A node at a leaf position
//! carries flat arcs (value sets, successor = TOP); a node at an
//! internal position (L, R) carries hierarchical arcs (prime = sub-SDD
//! over L, successor = SDD over R).
//!
//! Normalization at intern (the compressed-SDD subset): zero arcs
//! dropped, arcs with equal successor merged (prime = union of primes),
//! primes made pairwise disjoint, and a node whose (unique) prime is
//! TOP collapses to its successor. Terminals are global (libsdd
//! convention), so a prime that is the TOP of the left position
//! collapses the node.
//!
//! Operations: conjoin_lit / rename / image (a P/T transition as pre
//! and post literals) recurse along the vtree; the wrap event of the
//! ring spans the whole vtree, so it fires at the root - the
//! cross-level homomorphism, asserted in tests. union / meet /
//! complement are the standard SDD folds over the vtree with
//! memoization. count_combinations is libsdd's structural count.

use std::collections::{BTreeSet, HashMap};

use crate::hsdd_lane::{HsddId, Valuation};

/// The vtree: indexed nodes, each position with its variables in track
/// order.
#[derive(Clone, Debug)]
enum Vt {
    Leaf { variable: u64 },
    Node { left: usize, right: usize },
}

/// A binary vtree over the variables.
#[derive(Clone, Debug)]
pub struct Vtree {
    nodes: Vec<Vt>,
    vars: Vec<Vec<u64>>,
    root: usize,
}

impl Vtree {
    /// The philosophers vtree: cell i groups (pc_i, fork_i), the cells
    /// are balanced. Variables: pc_i = 2i, fork_i = 2i+1.
    pub fn philosophers(n: u64) -> Vtree {
        let mut nodes: Vec<Vt> = Vec::new();
        let mut vars: Vec<Vec<u64>> = Vec::new();
        let mut cell_ids: Vec<usize> = Vec::new();
        for i in 0..n {
            let pc = (2 * i) as usize;
            let fork = (2 * i + 1) as usize;
            nodes.push(Vt::Leaf {
                variable: 2 * i,
            });
            let pc_id = nodes.len() - 1;
            vars.push(vec![2 * i]);
            nodes.push(Vt::Leaf {
                variable: 2 * i + 1,
            });
            let fork_id = nodes.len() - 1;
            vars.push(vec![2 * i + 1]);
            let _ = (pc, fork);
            nodes.push(Vt::Node {
                left: pc_id,
                right: fork_id,
            });
            vars.push(vec![2 * i, 2 * i + 1]);
            cell_ids.push(nodes.len() - 1);
        }
        // Balance the cells pairwise, bottom-up.
        while cell_ids.len() > 1 {
            let mut next = Vec::new();
            let mut chunks = cell_ids.chunks(2);
            for pair in &mut chunks {
                if pair.len() == 2 {
                    let left_vars = vars[pair[0]].clone();
                    let right_vars = vars[pair[1]].clone();
                    let mut all = left_vars.clone();
                    all.extend(right_vars.iter().copied());
                    nodes.push(Vt::Node {
                        left: pair[0],
                        right: pair[1],
                    });
                    vars.push(all);
                    next.push(nodes.len() - 1);
                } else {
                    next.push(pair[0]);
                }
            }
            cell_ids = next;
        }
        let root = cell_ids[0];
        Vtree { nodes, vars, root }
    }

    /// The root position.
    pub fn root(&self) -> usize {
        self.root
    }

    /// The variables of a position, in track order.
    pub fn vars(&self, position: usize) -> &[u64] {
        &self.vars[position]
    }

    /// Whether the position is a leaf.
    pub fn is_leaf(&self, position: usize) -> bool {
        matches!(self.nodes[position], Vt::Leaf { .. })
    }

    /// The variable of a leaf position.
    pub fn leaf_variable(&self, position: usize) -> u64 {
        match self.nodes[position] {
            Vt::Leaf { variable } => variable,
            Vt::Node { .. } => panic!("not a leaf"),
        }
    }

    /// The left child of an internal position.
    pub fn left(&self, position: usize) -> usize {
        match self.nodes[position] {
            Vt::Node { left, .. } => left,
            Vt::Leaf { .. } => panic!("not an internal node"),
        }
    }

    /// The right child of an internal position.
    pub fn right(&self, position: usize) -> usize {
        match self.nodes[position] {
            Vt::Node { right, .. } => right,
            Vt::Leaf { .. } => panic!("not an internal node"),
        }
    }
}

/// One interned node of the hierarchical table.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Node {
    Term(bool),
    Nd {
        position: usize,
        arcs: Vec<(Valuation, HsddId)>,
    },
}

/// The hierarchical SDD table over a fixed vtree. All variables of the
/// philosophers have a 3-valued domain (e < h < t, f < m < p).
pub struct Table {
    vtree: Vtree,
    domain: u64,
    nodes: Vec<Node>,
    intern_map: HashMap<(usize, Vec<(Valuation, HsddId)>), HsddId>,
}

/// Sort key of a valuation.
fn valuation_key(valuation: &Valuation) -> (u8, Vec<u64>, u64) {
    match valuation {
        Valuation::Flat(values) => (0, values.iter().copied().collect(), 0),
        Valuation::Hier(id) => (1, Vec::new(), id.0),
    }
}

impl Table {
    /// A table over the philosophers vtree of size n (3-valued domain).
    pub fn philosophers(n: u64) -> Table {
        Table {
            vtree: Vtree::philosophers(n),
            domain: 3,
            nodes: vec![Node::Term(false), Node::Term(true)],
            intern_map: HashMap::new(),
        }
    }

    /// The vtree of the table.
    pub fn vtree(&self) -> &Vtree {
        &self.vtree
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
    pub fn get(&self, id: HsddId) -> Option<&Node> {
        self.nodes.get(id.0 as usize)
    }

    /// Number of interned nodes (the storage profile measure).
    pub fn len(&self) -> usize {
        self.nodes.len()
    }


    fn position_of(&self, id: HsddId) -> Option<usize> {
        match self.nodes.get(id.0 as usize) {
            Some(Node::Nd { position, .. }) => Some(*position),
            _ => None,
        }
    }

    /// Intern with normalization (the compressed-SDD subset).
    fn intern(&mut self, position: usize, mut arcs: Vec<(Valuation, HsddId)>) -> HsddId {
        if self.vtree.is_leaf(position) {
            // All leaf arcs point to TOP: merge into a single value set.
            let mut values = BTreeSet::new();
            for (valuation, successor) in &arcs {
                debug_assert_eq!(*successor, HsddId(1), "leaf arcs point to TOP");
                if let Valuation::Flat(vals) = valuation {
                    values.extend(vals.iter().copied());
                }
            }
            if values.is_empty() {
                return HsddId(0);
            }
            arcs = vec![(Valuation::Flat(values), HsddId(1))];
        } else {
            // Drop only zero primes; zero-successor arcs are kept: the
            // primes of a normalized node must COVER the left domain (the
            // remainder maps to BOT), which the union double-sum needs.
            arcs.retain(|(prime, successor)| *prime != Valuation::Hier(HsddId(0)));
            // Merge arcs with equal successor: prime = union of primes.
            let mut by_successor: HashMap<HsddId, Vec<HsddId>> = HashMap::new();
            for (prime, successor) in arcs.into_iter() {
                if let Valuation::Hier(sub) = prime {
                    by_successor.entry(successor).or_default().push(sub);
                }
            }
            let mut merged: Vec<(Valuation, HsddId)> = Vec::new();
            for (successor, subs) in by_successor {
                let mut prime = HsddId(0);
                for sub in subs {
                    prime = self.union_at(self.vtree.left(position), prime, sub);
                }
                merged.push((Valuation::Hier(prime), successor));
            }
            // Merge arcs with equal prime: the successor is the union of
            // the successors (rename can produce identical primes with
            // different successors).
            let right = self.vtree.right(position);
            let mut by_prime: HashMap<HsddId, HsddId> = HashMap::new();
            for (prime, successor) in merged {
                let Valuation::Hier(sub) = prime else {
                    continue;
                };
                let entry = by_prime.entry(sub).or_insert(HsddId(0));
                *entry = self.union_at(right, *entry, successor);
            }
            let mut merged: Vec<(Valuation, HsddId)> = Vec::new();
            for (sub, successor) in by_prime {
                merged.push((Valuation::Hier(sub), successor));
            }
            // Make the primes pairwise disjoint. The collapse rule
            // (a single TOP prime) is applied only AFTER the loop, so
            // the result never depends on the arc order.
            let left = self.vtree.left(position);
            let mut disjoint: Vec<(Valuation, HsddId)> = Vec::new();
            let mut covered_primes: Vec<HsddId> = Vec::new();
            for (prime, successor) in merged {
                let Valuation::Hier(sub) = prime else {
                    continue;
                };
                let rest = self.rest_of(left, &covered_primes);
                let prime_disjoint = self.meet_at(left, sub, rest);
                if prime_disjoint == HsddId(0) {
                    continue;
                }
                covered_primes.push(prime_disjoint);
                disjoint.push((Valuation::Hier(prime_disjoint), successor));
            }
            // A node whose arcs all point to BOT is BOT.
            if disjoint.iter().all(|(_, successor)| *successor == HsddId(0)) {
                return HsddId(0);
            }
            // A single TOP prime collapses the node to its successor.
            if disjoint.len() == 1 {
                let (prime, successor) = disjoint.pop().expect("one arc");
                if prime == Valuation::Hier(HsddId(1)) {
                    return successor;
                }
                disjoint.push((prime, successor));
            }
            // Cover: the remainder of the left domain maps to BOT.
            let remainder = self.rest_of(left, &covered_primes);
            if remainder != HsddId(0) && remainder != HsddId(1) {
                disjoint.push((Valuation::Hier(remainder), HsddId(0)));
            }
            arcs = disjoint;
            if arcs.is_empty() {
                return HsddId(0);
            }
        }
                arcs.sort_by(|a, b| valuation_key(&a.0).cmp(&valuation_key(&b.0)));
        let key = (position, arcs.clone());
        if let Some(id) = self.intern_map.get(&key) {
            return *id;
        }
        let id = HsddId(self.nodes.len() as u64);
        self.nodes.push(Node::Nd { position, arcs });
        self.intern_map.insert(key, id);
        id
    }

    /// The SDD of all words with variable = value (the literal), built
    /// along the vtree path.
    pub fn literal(&mut self, variable: u64, value: u64) -> HsddId {
        self.conjoin_lit(HsddId(1), variable, value)
    }

    /// Conjoin a literal (variable = value).
    pub fn conjoin_lit(&mut self, x: HsddId, variable: u64, value: u64) -> HsddId {
        fn rec(table: &mut Table, x: HsddId, position: usize, variable: u64, value: u64, memo: &mut HashMap<(HsddId, u64, u64), HsddId>) -> HsddId {
            if x == HsddId(0) {
                return x;
            }
            if x == HsddId(1) {
                // Build the literal along the vtree path from the
                // current position.
                return conjoin_build(table, position, variable, value);
            }
            if let Some(id) = memo.get(&(x, variable, value)) {
                return *id;
            }
            let vars = table.vtree.vars(position).to_vec();
            if !vars.contains(&variable) {
                return x;
            }
            let id = if table.vtree.is_leaf(position) {
                debug_assert_eq!(table.vtree.leaf_variable(position), variable);
                let Node::Nd { arcs, .. } = table.get(x).unwrap().clone() else {
                    return x;
                };
                let mut found = false;
                for (valuation, _) in &arcs {
                    if let Valuation::Flat(vals) = valuation {
                        if vals.contains(&value) {
                            found = true;
                        }
                    }
                }
                if found {
                    table.intern(position, vec![(
                        Valuation::Flat(BTreeSet::from([value])),
                        HsddId(1),
                    )])
                } else {
                    HsddId(0)
                }
            } else {
                let Node::Nd { arcs, .. } = table.get(x).unwrap().clone() else {
                    return x;
                };
                let left = table.vtree.left(position);
                let right = table.vtree.right(position);
                let left_vars = table.vtree.vars(left).to_vec();
                let rebuilt: Vec<(Valuation, HsddId)> = arcs
                    .into_iter()
                    .map(|(prime, successor)| {
                        if left_vars.contains(&variable) {
                            let Valuation::Hier(sub) = prime else {
                                return (prime, successor);
                            };
                            let sub_pos = if sub == HsddId(1) || sub == HsddId(0) { left } else { table.position_of(sub).expect("node") };
                            (Valuation::Hier(rec(table, sub, sub_pos, variable, value, memo)), successor)
                        } else {
                            let succ_pos = if successor == HsddId(1) || successor == HsddId(0) { right } else { table.position_of(successor).expect("node") };
                            (prime, rec(table, successor, succ_pos, variable, value, memo))
                        }
                    })
                    .collect();
                table.intern(position, rebuilt)
            };
            memo.insert((x, variable, value), id);
            id
        }
        let root = self.vtree.root();
        let position = if x == HsddId(0) || x == HsddId(1) { root } else { self.position_of(x).expect("node") };
        rec(self, x, position, variable, value, &mut HashMap::new())
    }

    /// Rename: set variable := value on every word (the substitution of
    /// the image).
    pub fn rename(&mut self, x: HsddId, variable: u64, value: u64) -> HsddId {
        fn rec(table: &mut Table, x: HsddId, position: usize, variable: u64, value: u64, memo: &mut HashMap<(HsddId, u64, u64), HsddId>) -> HsddId {
            if x == HsddId(0) {
                return x;
            }
            if x == HsddId(1) {
                return build_literal_rename(table, position, variable, value);
            }
            if let Some(id) = memo.get(&(x, variable, value)) {
                return *id;
            }
            let vars = table.vtree.vars(position).to_vec();
            if !vars.contains(&variable) {
                return x;
            }
            let id = if table.vtree.is_leaf(position) {
                table.intern(position, vec![(
                    Valuation::Flat(BTreeSet::from([value])),
                    HsddId(1),
                )])
            } else {
                let Node::Nd { arcs, .. } = table.get(x).unwrap().clone() else {
                    return x;
                };
                let left = table.vtree.left(position);
                let right = table.vtree.right(position);
                let left_vars = table.vtree.vars(left).to_vec();
                let rebuilt: Vec<(Valuation, HsddId)> = arcs
                    .into_iter()
                    .map(|(prime, successor)| {
                        if left_vars.contains(&variable) {
                            let Valuation::Hier(sub) = prime else {
                                return (prime, successor);
                            };
                            let sub_pos = if sub == HsddId(1) || sub == HsddId(0) { left } else { table.position_of(sub).expect("node") };
                            (Valuation::Hier(rec(table, sub, sub_pos, variable, value, memo)), successor)
                        } else {
                            let succ_pos = if successor == HsddId(1) || successor == HsddId(0) { right } else { table.position_of(successor).expect("node") };
                            (prime, rec(table, successor, succ_pos, variable, value, memo))
                        }
                    })
                    .collect();
                table.intern(position, rebuilt)
            };
            memo.insert((x, variable, value), id);
            id
        }
        fn build_literal_rename(table: &mut Table, position: usize, variable: u64, value: u64) -> HsddId {
            // The TOP at `position` renamed: the literal v = value,
            // built from the current position.
            conjoin_build(table, position, variable, value)
        }
        rec(self, x, if x == HsddId(0) || x == HsddId(1) { self.vtree.root() } else { self.position_of(x).expect("node") }, variable, value, &mut HashMap::new())
    }

    /// Image of a set under a P/T transition (pre literals, post
    /// literals): the post-states of the pre-states.
    pub fn image(&mut self, set: HsddId, pre: &[(u64, u64)], post: &[(u64, u64)]) -> HsddId {
        let mut conditioned = set;
        for &(variable, value) in pre {
            conditioned = self.conjoin_lit(conditioned, variable, value);
        }
        if conditioned == HsddId(0) {
            return HsddId(0);
        }
        let mut moved = conditioned;
        for &(variable, _) in pre {
            let post_value = post
                .iter()
                .find(|(v, _)| *v == variable)
                .map(|(_, value)| *value)
                .unwrap_or(0);
            moved = self.rename(moved, variable, post_value);
        }
        moved
    }

    /// Conjunction of two SDDs (the SDD meet). The operands may live
    /// at different positions: the one at the higher position
    /// descends, threading the other unchanged.
    fn meet_at(&mut self, position: usize, left: HsddId, right: HsddId) -> HsddId {
        fn rec(table: &mut Table, left: HsddId, right: HsddId, memo: &mut HashMap<(HsddId, HsddId), HsddId>) -> HsddId {
            if left == HsddId(0) || right == HsddId(0) {
                return HsddId(0);
            }
            if left == HsddId(1) {
                return right;
            }
            if right == HsddId(1) {
                return left;
            }
            if left == right {
                return left;
            }
            if let Some(id) = memo.get(&(left, right)) {
                return *id;
            }
            let pl = table.position_of(left).expect("node");
            let pr = table.position_of(right).expect("node");
            let id = if pl == pr {
                let position = pl;
                if table.vtree.is_leaf(position) {
                    let (Node::Nd { arcs: la, .. }, Node::Nd { arcs: ra, .. }) =
                        (table.get(left).unwrap().clone(), table.get(right).unwrap().clone())
                    else {
                        return HsddId(0);
                    };
                    let lvals: BTreeSet<u64> = la
                        .iter()
                        .filter_map(|(v, _)| match v {
                            Valuation::Flat(vals) => Some(vals.clone()),
                            _ => None,
                        })
                        .flatten()
                        .collect();
                    let rvals: BTreeSet<u64> = ra
                        .iter()
                        .filter_map(|(v, _)| match v {
                            Valuation::Flat(vals) => Some(vals.clone()),
                            _ => None,
                        })
                        .flatten()
                        .collect();
                    let intersection: BTreeSet<u64> = lvals.intersection(&rvals).copied().collect();
                    if intersection.is_empty() {
                        HsddId(0)
                    } else {
                        table.intern(position, vec![(Valuation::Flat(intersection), HsddId(1))])
                    }
                } else {
                    let (Node::Nd { arcs: la, .. }, Node::Nd { arcs: ra, .. }) =
                        (table.get(left).unwrap().clone(), table.get(right).unwrap().clone())
                    else {
                        return HsddId(0);
                    };
                    let left_child = table.vtree.left(position);
                    let right_child = table.vtree.right(position);
                    let mut arcs: Vec<(Valuation, HsddId)> = Vec::new();
                    for (lp, ls) in &la {
                        for (rp, rs) in &ra {
                            let Valuation::Hier(lsub) = lp else {
                                continue;
                            };
                            let Valuation::Hier(rsub) = rp else {
                                continue;
                            };
                            let prime = rec(table, *lsub, *rsub, memo);
                            if prime == HsddId(0) {
                                continue;
                            }
                            let successor = rec(table, *ls, *rs, memo);
                            if successor == HsddId(0) {
                                continue;
                            }
                            arcs.push((Valuation::Hier(prime), successor));
                        }
                    }
                    table.intern(position, arcs)
                }
            } else {
                // Different positions: the node at the higher position
                // descends, threading the other.
                let (high, low, high_pos, low_pos) = if table.vtree.vars(pl).len() > table.vtree.vars(pr).len() {
                    (left, right, pl, pr)
                } else {
                    (right, left, pr, pl)
                };
                let Node::Nd { arcs, .. } = table.get(high).unwrap().clone() else {
                    return HsddId(0);
                };
                let left_child = table.vtree.left(high_pos);
                let right_child = table.vtree.right(high_pos);
                let low_vars = table.vtree.vars(low_pos).to_vec();
                let rebuilt: Vec<(Valuation, HsddId)> = arcs
                    .into_iter()
                    .map(|(prime, successor)| {
                        if table.vtree.vars(left_child).iter().any(|v| low_vars.contains(v)) {
                            let Valuation::Hier(sub) = prime else {
                                return (prime, successor);
                            };
                            (Valuation::Hier(rec(table, sub, low, memo)), successor)
                        } else {
                            (prime, rec(table, successor, low, memo))
                        }
                    })
                    .collect();
                table.intern(high_pos, rebuilt)
            };
            memo.insert((left, right), id);
            id
        }
        rec(self, left, right, &mut HashMap::new())
    }

    /// Union of two SDDs, by De Morgan: x v y = comp(comp x /\ comp y).
    /// Positions may differ; complement and meet derive them from the
    /// nodes.
    fn union_at(&mut self, _position: usize, left: HsddId, right: HsddId) -> HsddId {
        if left == HsddId(0) {
            return right;
        }
        if right == HsddId(0) || left == right {
            return left;
        }
        if left == HsddId(1) || right == HsddId(1) {
            return HsddId(1);
        }
        let comp_left = comp_any(self, left);
        let comp_right = comp_any(self, right);
        let meet = self.meet_at(0, comp_left, comp_right);
        comp_any(self, meet)
    }

    /// Complement of an SDD at the given position (the position must
    /// carry the whole variable domain).
    fn complement_at(&mut self, _position: usize, x: HsddId) -> HsddId {
        fn rec(table: &mut Table, x: HsddId, memo: &mut HashMap<HsddId, HsddId>) -> HsddId {
            if x == HsddId(0) {
                return HsddId(1);
            }
            if x == HsddId(1) {
                return HsddId(0);
            }
            if let Some(id) = memo.get(&x) {
                return *id;
            }
            // The node's own position: a collapsed node may live deeper
            // than the position it is threaded through.
            let position = table.position_of(x).expect("node");
            let id = if table.vtree.is_leaf(position) {
                let Node::Nd { arcs, .. } = table.get(x).unwrap().clone() else {
                    return HsddId(1);
                };
                let mut vals = BTreeSet::new();
                for (valuation, _) in &arcs {
                    if let Valuation::Flat(v) = valuation {
                        vals.extend(v.iter().copied());
                    }
                }
                let full: BTreeSet<u64> = (0..table.domain).collect();
                let rest: BTreeSet<u64> = full.difference(&vals).copied().collect();
                if rest.is_empty() {
                    HsddId(0)
                } else {
                    table.intern(position, vec![(Valuation::Flat(rest), HsddId(1))])
                }
            } else {
                let Node::Nd { arcs, .. } = table.get(x).unwrap().clone() else {
                    return HsddId(1);
                };
                let left_child = table.vtree.left(position);
                let right_child = table.vtree.right(position);
                let mut primes: Vec<HsddId> = Vec::new();
                let mut rebuilt: Vec<(Valuation, HsddId)> = Vec::new();
                for (prime, successor) in &arcs {
                    let Valuation::Hier(sub) = prime else {
                        continue;
                    };
                    primes.push(*sub);
                    let comp_succ = rec(table, *successor, memo);
                    rebuilt.push((Valuation::Hier(*sub), comp_succ));
                }
                // The remainder of the left domain maps to TOP of the
                // right position. By De Morgan, the complement of the
                // union of the (disjoint) primes is the meet of their
                // complements - no union needed here.
                let mut remainder = HsddId(1);
                for sub in &primes {
                    let comp_sub = rec(table, *sub, memo);
                    remainder = table.meet_at(left_child, remainder, comp_sub);
                }
                if remainder != HsddId(0) {
                    rebuilt.push((Valuation::Hier(remainder), HsddId(1)));
                }
                table.intern(position, rebuilt)
            };
            memo.insert(x, id);
            id
        }
        rec(self, x, &mut HashMap::new())
    }

    /// Debug: raw intern at a position.

    /// Debug: complement of a node at its own position.

    /// The part of `position`'s domain not covered by the given
    /// pairwise-disjoint primes: by De Morgan, the meet of their
    /// complements.
    fn rest_of(&mut self, position: usize, primes: &[HsddId]) -> HsddId {
        let mut rest = HsddId(1);
        for prime in primes {
            let comp = self.complement_at(position, *prime);
            rest = self.meet_at(position, rest, comp);
        }
        rest
    }

    /// Debug: meet of two nodes at the same position.

    /// Conjunction of two SDDs (the public entry point).
    pub fn meet(&mut self, left: HsddId, right: HsddId) -> HsddId {
        self.meet_at(0, left, right)
    }

    /// Complement of an SDD (the public entry point).
    pub fn complement(&mut self, x: HsddId) -> HsddId {
        comp_any(self, x)
    }

    /// Union of two roots (the public entry point). Positions may
    /// differ: union_at derives them from the nodes.
    pub fn union(&mut self, left: HsddId, right: HsddId) -> HsddId {
        if left == HsddId(0) {
            return right;
        }
        if right == HsddId(0) || left == right {
            return left;
        }
        if left == HsddId(1) || right == HsddId(1) {
            return HsddId(1);
        }
        let position = self.position_of(left).expect("node");
        self.union_at(position, left, right)
    }
}

/// Complement of any node (terminals included), at its own position.
fn comp_any(table: &mut Table, x: HsddId) -> HsddId {
    if x == HsddId(0) {
        return HsddId(1);
    }
    if x == HsddId(1) {
        return HsddId(0);
    }
    let position = table.position_of(x).expect("node");
    table.complement_at(position, x)
}

/// Build the literal (variable = value) at a vtree position: the
/// path from `position` down to the variable's leaf, the other branches
/// left as TOP.
fn conjoin_build(table: &mut Table, position: usize, variable: u64, value: u64) -> HsddId {
    if table.vtree.is_leaf(position) {
        debug_assert_eq!(table.vtree.leaf_variable(position), variable);
        return table.intern(
            position,
            vec![(Valuation::Flat(BTreeSet::from([value])), HsddId(1))],
        );
    }
    let left = table.vtree.left(position);
    let right = table.vtree.right(position);
    if table.vtree.vars(left).contains(&variable) {
        let sub = conjoin_build(table, left, variable, value);
        table.intern(position, vec![(Valuation::Hier(sub), HsddId(1))])
    } else {
        let sub = conjoin_build(table, right, variable, value);
        table.intern(position, vec![(Valuation::Hier(HsddId(1)), sub)])
    }
}

/// libsdd `count_combinations`: the structural count fold over the
/// hierarchy. The fold is position-aware: the TOP terminal at a
/// position counts the whole domain of that position's variables.
pub fn count_combinations(table: &Table, id: HsddId) -> u128 {
    fn domain_size(table: &Table, position: usize) -> u128 {
        table.vtree.vars(position).iter().map(|_| table.domain as u128).product()
    }
    fn rec(table: &Table, id: HsddId, position: usize, memo: &mut HashMap<(HsddId, usize), u128>) -> u128 {
        if let Some(value) = memo.get(&(id, position)) {
            return *value;
        }
        let value = match table.get(id).expect("live node") {
            Node::Term(false) => 0,
            Node::Term(true) => domain_size(table, position),
            Node::Nd { position: node_position, arcs } => {
                if *node_position != position {
                    // The node lives deeper (a collapsed prime): count
                    // it at its own position, the remaining variables
                    // of `position` are free.
                    let node_vars = table.vtree.vars(*node_position);
                    let extra: u128 = table.vtree.vars(position)
                        .iter()
                        .filter(|v| !node_vars.contains(v))
                        .map(|_| table.domain as u128)
                        .product();
                    return rec(table, id, *node_position, memo) * extra;
                }
                let mut total = 0u128;
                if table.vtree.is_leaf(position) {
                    // Leaf arcs point to TOP over the empty remainder.
                    for (valuation, _) in arcs {
                        if let Valuation::Flat(values) = valuation {
                            total += values.len() as u128;
                        }
                    }
                } else {
                    let left = table.vtree.left(position);
                    let right = table.vtree.right(position);
                    for (valuation, successor) in arcs {
                        let Valuation::Hier(sub) = valuation else {
                            continue;
                        };
                        total += rec(table, *sub, left, memo) * rec(table, *successor, right, memo);
                    }
                }
                total
            }
        };
        memo.insert((id, position), value);
        value
    }
    let root = table.vtree().root();
    let mut memo = HashMap::new();
    rec(table, id, root, &mut memo)
}

/// Per-level saturation work counters, with the wrap (seam) events
/// counted separately.
#[derive(Clone, Debug, Default)]
pub struct SaturationStats {
    /// Firings per position.
    pub firings_per_level: Vec<u64>,
    /// Firings of the wrap (seam) events.
    pub wrap_firings: u64,
}

/// Saturate the hierarchical SDD from the initial marking, bottom-up over
/// the interleaved positions, without any enumeration.
pub fn saturate(
    events: &[crate::interleaved_lane::Event],
    n: u64,
) -> (Table, HsddId, SaturationStats) {
    let number_positions = 2 * n;
    let mut table = Table::philosophers(n);
    // Initial marking: all thinking (t = 2), all forks free (f = 0),
    // conjoined in ascending position order.
    let mut current = table.one();
    for i in 0..n {
        current = table.conjoin_lit(current, 2 * i, 2);
        current = table.conjoin_lit(current, 2 * i + 1, 0);
    }
    let mut stats = SaturationStats {
        firings_per_level: vec![0; number_positions as usize],
        wrap_firings: 0,
    };
    loop {
        let mut changed = false;
        for pos in (0..number_positions).rev() {
            for event in events {
                if event.top() != pos {
                    continue;
                }
                let fired = table.image(current, &event.pre, &event.post);
                if fired != table.zero() {
                    let added = table.union(current, fired);
                    if added != current {
                        current = added;
                        stats.firings_per_level[pos as usize] += 1;
                        let support: Vec<u64> = event
                            .pre
                            .iter()
                            .chain(event.post.iter())
                            .map(|(p, _)| *p)
                            .collect();
                        if support.contains(&1) && support.contains(&(number_positions - 1)) {
                            stats.wrap_firings += 1;
                        }
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    (table, current, stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_complement() {
        let mut t = Table::philosophers(3);
        let a = t.literal(0, 1); // pc0 = h, count at root = 3^5 = 243
        assert_eq!(count_combinations(&t, a), 243);
        let ca = t.complement(a);
        assert_eq!(count_combinations(&t, ca), 729 - 243);
    }

    #[test]
    fn meet_and_union_two_literals() {
        let mut t = Table::philosophers(3);
        let a = t.literal(0, 1);
        let b = t.literal(1, 1);
        let m = t.meet(a, b);
        assert_eq!(count_combinations(&t, m), 81);
        let u = t.union(a, b);
        assert_eq!(count_combinations(&t, u), 243 + 243 - 81);
    }

    #[test]
    fn rename_moves_the_literal() {
        let mut t = Table::philosophers(3);
        let a = t.literal(0, 2);
        let r = t.rename(a, 0, 1);
        assert_eq!(count_combinations(&t, r), 243);
    }

    #[test]
    fn image_of_full_cube_is_the_literal() {
        let mut t = Table::philosophers(3);
        let img = t.image(t.one(), &[(0, 2)], &[(0, 1)]);
        assert_eq!(count_combinations(&t, img), 243);
    }
}
