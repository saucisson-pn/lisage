//! The hierarchical SDD lane over a real controller (vtree), rebuilt
//! around declared operations: an [`Op`] declares the controller nodes
//! (places, and through them the cells) it reads and the ones it
//! writes, and defines the write computation (assignment). Engines
//! consume that declaration; the saturation ([`saturate`]) is the one
//! wired here: it fires each operation locally, at the top cell of its
//! declared support. Lane-local: the blind pool and the kernel are
//! untouched (C6 discipline).
//!
//! Correspondence with ahamez/libsdd in hsdd mode, the reference the
//! bench runs (`docker/libsdd/libsdd_reach.cpp`):
//! - Data structure: the hierarchical SDD of `sdd/dd/definition.hh`.
//!   Hierarchical nodes carry arcs (prime sub-SDD, successor), flat
//!   nodes carry arcs (value set, successor). The controller (the
//!   order) is the spine of the bench harness: cell i nests the place
//!   chain [pc_i, fork_i], cells are chained, cell 0 at the root.
//! - Kernel: direct, no complement anywhere (the library has none).
//!   The n-ary union of `sdd/dd/sum.hh` refines valuations by
//!   intersection and difference; intersection and difference follow
//!   `sdd/dd/intersection.hh` and `sdd/dd/difference.hh`. All
//!   operations obey the same-level contract of
//!   `sdd/dd/check_compatibility.hh` (a violation is a bug, it panics
//!   like the library's `top` throw) and are cached for the whole run,
//!   the library's persistent operation caches.
//! - Interning is canonical, like `alpha_builder` plus the unique
//!   table: arcs with the same successor are merged, arcs are stored
//!   in a fixed sorted order, so a node's form never depends on the
//!   order in which it was computed. There is no normalization pass
//!   derived from complements; the operations maintain the canonical
//!   form by construction.
//! - Saturation is local, like the rewritten `fixpoint(sum(...))` of
//!   pnmc's classic lane: every cell runs its own fixpoint, the
//!   successors (deeper cells) are re-saturated after every pass (the
//!   F part of `sdd/hom/saturation_fixpoint.hh`), and the operations
//!   whose declared top cell is this one fire there (the G part). The
//!   read and write cofactor memos (per node, place, values or value)
//!   play the role of the hom evaluation cache of
//!   `sdd/hom/definition.hh`: applying a declared read or write is a
//!   pure function of the node, computed once per node, never once
//!   per path through the shared structure.
//!
//! Deliberate divergence, per the lane's direction: there is no
//! inductive-homomorphism algebra here. The operation is the
//! declaration (reads, writes, computation) and the engines consume
//! it; the saturation is the first consumer.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::interleaved_lane::{Event, F, T};

/// A live SDD identifier: 0 is the |0| terminal, 1 is the |1|
/// terminal, anything else indexes the table's nodes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SddId(u64);

/// The |0| terminal.
const ZERO: SddId = SddId(0);
/// The |1| terminal (the empty order only).
const ONE: SddId = SddId(1);

/// One interned node of the hierarchical table: a flat node over a
/// place (the leaves of the controller), or a hierarchical node over a
/// cell (the internal levels).
#[derive(Clone, Debug)]
enum Node {
    /// A flat node: arcs (value set, successor).
    Flat {
        /// The place (variable) of this node.
        place: u64,
        /// The arcs: pairwise disjoint value sets, no dead arc.
        arcs: Vec<(BTreeSet<u64>, SddId)>,
    },
    /// A hierarchical node: arcs (prime, successor).
    Hier {
        /// The cell (artificial variable) of this node.
        cell: u64,
        /// The arcs: pairwise disjoint primes, no dead arc.
        arcs: Vec<(SddId, SddId)>,
    },
}

/// The canonical key of a node, for the unique table: the arcs in a
/// fixed sorted order, already merged by successor.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum NodeKey {
    /// The key of a flat node.
    Flat {
        /// The place.
        place: u64,
        /// The arcs: (sorted values, successor), sorted.
        arcs: Vec<(Vec<u64>, SddId)>,
    },
    /// The key of a hierarchical node.
    Hier {
        /// The cell.
        cell: u64,
        /// The arcs: (prime, successor), sorted.
        arcs: Vec<(SddId, SddId)>,
    },
}

/// One level of the controller: a cell (hierarchical level, one per
/// philosopher) or a place (flat level, the pc or the fork of one
/// cell).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Level {
    /// The hierarchical level of cell `n`.
    Cell(u64),
    /// The flat level of place `n`.
    Place(u64),
}

/// The hierarchical SDD table over the philosophers controller: cells
/// chained as a spine (cell 0 at the root), each cell nesting its
/// place chain [pc, fork]. All variables are 3-valued (e < h < t,
/// f < m < p).
pub struct Table {
    /// The number of cells (philosophers).
    cells: u64,
    /// The interned non-terminal nodes, identifier minus 2 indexes here.
    nodes: Vec<Node>,
    /// The unique table: canonical key to identifier.
    intern_map: HashMap<NodeKey, SddId>,
    /// The persistent n-ary union cache.
    sum_cache: HashMap<Vec<SddId>, SddId>,
    /// The persistent intersection cache.
    intersection_cache: HashMap<(SddId, SddId), SddId>,
    /// The persistent difference cache.
    difference_cache: HashMap<(SddId, SddId), SddId>,
}

impl Table {
    /// A table over the philosophers controller of `cells` cells.
    pub fn philosophers(cells: u64) -> Table {
        Table {
            cells,
            nodes: Vec::new(),
            intern_map: HashMap::new(),
            sum_cache: HashMap::new(),
            intersection_cache: HashMap::new(),
            difference_cache: HashMap::new(),
        }
    }

    /// The number of cells of the controller.
    pub fn cells(&self) -> u64 {
        self.cells
    }

    /// The number of interned nodes, the two terminals included (the
    /// storage profile measure, comparable with the previous lane).
    pub fn len(&self) -> usize {
        self.nodes.len() + 2
    }

    /// The node behind a non-terminal identifier.
    fn get(&self, ident: SddId) -> &Node {
        debug_assert!(ident.0 >= 2, "the terminals have no node");
        &self.nodes[(ident.0 - 2) as usize]
    }

    /// Intern a flat node: drop dead arcs (empty values, |0|
    /// successor), merge arcs with the same successor (union of the
    /// value sets), store the arcs in a fixed sorted order.
    fn intern_flat(&mut self, place: u64, arcs: Vec<(BTreeSet<u64>, SddId)>) -> SddId {
        let mut by_successor: BTreeMap<SddId, BTreeSet<u64>> = BTreeMap::new();
        for (values, successor) in arcs {
            if successor == ZERO || values.is_empty() {
                continue;
            }
            by_successor.entry(successor).or_default().extend(values);
        }
        if by_successor.is_empty() {
            return ZERO;
        }
        let mut key_arcs: Vec<(Vec<u64>, SddId)> = by_successor
            .iter()
            .map(|(successor, values)| (values.iter().copied().collect(), *successor))
            .collect();
        key_arcs.sort();
        let key = NodeKey::Flat {
            place,
            arcs: key_arcs.clone(),
        };
        if let Some(ident) = self.intern_map.get(&key) {
            return *ident;
        }
        let ident = SddId(self.nodes.len() as u64 + 2);
        let node_arcs: Vec<(BTreeSet<u64>, SddId)> = key_arcs
            .into_iter()
            .map(|(values, successor)| (values.into_iter().collect(), successor))
            .collect();
        self.nodes.push(Node::Flat {
            place,
            arcs: node_arcs,
        });
        self.intern_map.insert(key, ident);
        ident
    }

    /// Intern a hierarchical node: drop dead arcs (|0| prime, |0|
    /// successor), merge arcs with the same successor (union of the
    /// primes), store the arcs in a fixed sorted order.
    fn intern_hier(&mut self, cell: u64, arcs: Vec<(SddId, SddId)>) -> SddId {
        let mut by_successor: BTreeMap<SddId, SddId> = BTreeMap::new();
        for (prime, successor) in arcs {
            if prime == ZERO || successor == ZERO {
                continue;
            }
            match by_successor.get(&successor).copied() {
                Some(existing) => {
                    let merged = self.sum(&[existing, prime]);
                    by_successor.insert(successor, merged);
                }
                None => {
                    by_successor.insert(successor, prime);
                }
            }
        }
        if by_successor.is_empty() {
            return ZERO;
        }
        let mut key_arcs: Vec<(SddId, SddId)> = by_successor
            .iter()
            .map(|(successor, prime)| (*prime, *successor))
            .collect();
        key_arcs.sort();
        let key = NodeKey::Hier {
            cell,
            arcs: key_arcs.clone(),
        };
        if let Some(ident) = self.intern_map.get(&key) {
            return *ident;
        }
        let ident = SddId(self.nodes.len() as u64 + 2);
        self.nodes.push(Node::Hier { cell, arcs: key_arcs });
        self.intern_map.insert(key, ident);
        ident
    }

    /// The same-level contract of `check_compatibility.hh`: same kind,
    /// same variable, else the operands are incompatible and the
    /// operation is a bug (the library throws `top`, we panic).
    fn check_same(&self, left: SddId, right: SddId) {
        if left == ZERO || right == ZERO || left == ONE || right == ONE {
            return;
        }
        match (self.get(left), self.get(right)) {
            (
                Node::Flat {
                    place: left_place, ..
                },
                Node::Flat {
                    place: right_place, ..
                },
            ) => {
                debug_assert_eq!(left_place, right_place, "top: incompatible operands");
            }
            (
                Node::Hier {
                    cell: left_cell, ..
                },
                Node::Hier {
                    cell: right_cell, ..
                },
            ) => {
                debug_assert_eq!(left_cell, right_cell, "top: incompatible operands");
            }
            _ => unreachable!("top: mixed kinds"),
        }
    }

    /// The n-ary union of `sdd/dd/sum.hh`: direct refinement of the
    /// valuations, never a complement. Flat nodes take the linear path
    /// (value to successors, then successor to union of values),
    /// hierarchical nodes the pairwise refinement by intersection and
    /// difference, then the square union (successor to union of
    /// primes). Cached on the sorted, deduplicated operand list.
    pub fn sum(&mut self, idents: &[SddId]) -> SddId {
        let mut canonical: Vec<SddId> = idents
            .iter()
            .copied()
            .filter(|ident| *ident != ZERO)
            .collect();
        canonical.sort();
        canonical.dedup();
        if canonical.is_empty() {
            return ZERO;
        }
        if canonical.len() == 1 {
            return canonical[0];
        }
        if canonical.iter().any(|ident| *ident == ONE) {
            unreachable!("sum with the |1| terminal mid-order");
        }
        let key = canonical.clone();
        if let Some(hit) = self.sum_cache.get(&key) {
            return *hit;
        }
        for other in &canonical[1..] {
            self.check_same(canonical[0], *other);
        }
        let head = self.get(canonical[0]).clone();
        let result = match head {
            Node::Flat { place, .. } => {
                let mut value_to_successors: BTreeMap<u64, Vec<SddId>> = BTreeMap::new();
                for ident in &canonical {
                    let Node::Flat {
                        arcs: node_arcs, ..
                    } = self.get(*ident).clone()
                    else {
                        unreachable!("flat node expected");
                    };
                    for (values, successor) in node_arcs {
                        for value in values {
                            value_to_successors
                                .entry(value)
                                .or_default()
                                .push(successor);
                        }
                    }
                }
                let mut successor_to_values: BTreeMap<SddId, BTreeSet<u64>> = BTreeMap::new();
                for (value, successors) in value_to_successors {
                    let merged = self.sum(&successors);
                    successor_to_values.entry(merged).or_default().insert(value);
                }
                let new_arcs: Vec<(BTreeSet<u64>, SddId)> = successor_to_values
                    .into_iter()
                    .map(|(successor, values)| (values, successor))
                    .collect();
                self.intern_flat(place, new_arcs)
            }
            Node::Hier { cell, arcs } => {
                // The covered valuations stay a partition; each piece
                // carries the successors of every arc that covers it.
                let mut partition: Vec<(SddId, Vec<SddId>)> = Vec::new();
                for (prime, successor) in arcs {
                    match partition.iter_mut().find(|entry| entry.0 == prime) {
                        Some(found) => found.1.push(successor),
                        None => partition.push((prime, vec![successor])),
                    }
                }
                for ident in &canonical[1..] {
                    let Node::Hier {
                        arcs: node_arcs, ..
                    } = self.get(*ident).clone()
                    else {
                        unreachable!("hier node expected");
                    };
                    for (valuation, successor) in node_arcs {
                        let mut pieces: Vec<(SddId, Vec<SddId>)> = Vec::new();
                        let mut covered = valuation;
                        for (refined, refined_successors) in &partition {
                            let inter = self.intersection(*refined, valuation);
                            if inter != ZERO {
                                let mut combined = refined_successors.clone();
                                combined.push(successor);
                                pieces.push((inter, combined));
                                let rest = self.difference(*refined, inter);
                                if rest != ZERO {
                                    pieces.push((rest, refined_successors.clone()));
                                }
                                covered = self.difference(covered, inter);
                            } else {
                                pieces.push((*refined, refined_successors.clone()));
                            }
                        }
                        if covered != ZERO {
                            pieces.push((covered, vec![successor]));
                        }
                        // Pieces coming from equal primes of different
                        // arcs must merge before the next refinement.
                        let mut merged_pieces: Vec<(SddId, Vec<SddId>)> = Vec::new();
                        for (piece_valuation, piece_successors) in pieces {
                            match merged_pieces
                                .iter_mut()
                                .find(|entry| entry.0 == piece_valuation)
                            {
                                Some(found) => found.1.extend(piece_successors),
                                None => {
                                    merged_pieces.push((piece_valuation, piece_successors))
                                }
                            }
                        }
                        partition = merged_pieces;
                    }
                }
                let mut successor_to_primes: BTreeMap<SddId, SddId> = BTreeMap::new();
                for (valuation, successors) in partition {
                    let merged = self.sum(&successors);
                    match successor_to_primes.get(&merged).copied() {
                        Some(existing) => {
                            let union_prime = self.sum(&[existing, valuation]);
                            successor_to_primes.insert(merged, union_prime);
                        }
                        None => {
                            successor_to_primes.insert(merged, valuation);
                        }
                    }
                }
                let new_arcs: Vec<(SddId, SddId)> = successor_to_primes
                    .into_iter()
                    .map(|(successor, prime)| (prime, successor))
                    .collect();
                self.intern_hier(cell, new_arcs)
            }
        };
        self.sum_cache.insert(key, result);
        result
    }

    /// The intersection of `sdd/dd/intersection.hh`: pairwise arcs,
    /// valuation and successor both intersected. Cached.
    pub fn intersection(&mut self, left: SddId, right: SddId) -> SddId {
        if left == ZERO || right == ZERO {
            return ZERO;
        }
        if left == ONE {
            return right;
        }
        if right == ONE {
            return left;
        }
        if left == right {
            return left;
        }
        let key = if left < right {
            (left, right)
        } else {
            (right, left)
        };
        if let Some(hit) = self.intersection_cache.get(&key) {
            return *hit;
        }
        self.check_same(left, right);
        let node_left = self.get(left).clone();
        let node_right = self.get(right).clone();
        let result = match (node_left, node_right) {
            (
                Node::Flat {
                    place,
                    arcs: left_arcs,
                },
                Node::Flat {
                    arcs: right_arcs, ..
                },
            ) => {
                let mut new_arcs: Vec<(BTreeSet<u64>, SddId)> = Vec::new();
                for (left_values, left_successor) in &left_arcs {
                    for (right_values, right_successor) in &right_arcs {
                        let values: BTreeSet<u64> =
                            left_values.intersection(right_values).copied().collect();
                        if !values.is_empty() {
                            let successor =
                                self.intersection(*left_successor, *right_successor);
                            if successor != ZERO {
                                new_arcs.push((values, successor));
                            }
                        }
                    }
                }
                self.intern_flat(place, new_arcs)
            }
            (
                Node::Hier {
                    cell,
                    arcs: left_arcs,
                },
                Node::Hier {
                    arcs: right_arcs, ..
                },
            ) => {
                let mut new_arcs: Vec<(SddId, SddId)> = Vec::new();
                for (left_prime, left_successor) in &left_arcs {
                    for (right_prime, right_successor) in &right_arcs {
                        let prime = self.intersection(*left_prime, *right_prime);
                        if prime != ZERO {
                            let successor =
                                self.intersection(*left_successor, *right_successor);
                            if successor != ZERO {
                                new_arcs.push((prime, successor));
                            }
                        }
                    }
                }
                self.intern_hier(cell, new_arcs)
            }
            _ => unreachable!("top: mixed kinds"),
        };
        self.intersection_cache.insert(key, result);
        result
    }

    /// The difference of `sdd/dd/difference.hh`: the left arcs minus
    /// the union of the right valuations, then the common parts with
    /// the difference propagated on the successors. Cached.
    pub fn difference(&mut self, left: SddId, right: SddId) -> SddId {
        if left == ZERO {
            return ZERO;
        }
        if right == ZERO {
            return left;
        }
        if left == right {
            return ZERO;
        }
        let key = (left, right);
        if let Some(hit) = self.difference_cache.get(&key) {
            return *hit;
        }
        self.check_same(left, right);
        let node_left = self.get(left).clone();
        let node_right = self.get(right).clone();
        let result = match (node_left, node_right) {
            (
                Node::Flat {
                    place,
                    arcs: left_arcs,
                },
                Node::Flat {
                    arcs: right_arcs, ..
                },
            ) => {
                let mut right_union: BTreeSet<u64> = BTreeSet::new();
                for (values, _) in &right_arcs {
                    right_union.extend(values.iter().copied());
                }
                let mut new_arcs: Vec<(BTreeSet<u64>, SddId)> = Vec::new();
                for (values, successor) in &left_arcs {
                    let rest: BTreeSet<u64> =
                        values.difference(&right_union).copied().collect();
                    if !rest.is_empty() {
                        new_arcs.push((rest, *successor));
                    }
                }
                for (left_values, left_successor) in &left_arcs {
                    for (right_values, right_successor) in &right_arcs {
                        let values: BTreeSet<u64> =
                            left_values.intersection(right_values).copied().collect();
                        if !values.is_empty() {
                            let successor =
                                self.difference(*left_successor, *right_successor);
                            if successor != ZERO {
                                new_arcs.push((values, successor));
                            }
                        }
                    }
                }
                self.intern_flat(place, new_arcs)
            }
            (
                Node::Hier {
                    cell,
                    arcs: left_arcs,
                },
                Node::Hier {
                    arcs: right_arcs, ..
                },
            ) => {
                let right_primes: Vec<SddId> =
                    right_arcs.iter().map(|(prime, _)| *prime).collect();
                let right_union = self.sum(&right_primes);
                let mut new_arcs: Vec<(SddId, SddId)> = Vec::new();
                for (prime, successor) in &left_arcs {
                    let rest = self.difference(*prime, right_union);
                    if rest != ZERO {
                        new_arcs.push((rest, *successor));
                    }
                }
                for (left_prime, left_successor) in &left_arcs {
                    for (right_prime, right_successor) in &right_arcs {
                        let prime = self.intersection(*left_prime, *right_prime);
                        if prime != ZERO {
                            let successor =
                                self.difference(*left_successor, *right_successor);
                            if successor != ZERO {
                                new_arcs.push((prime, successor));
                            }
                        }
                    }
                }
                self.intern_hier(cell, new_arcs)
            }
            _ => unreachable!("top: mixed kinds"),
        };
        self.difference_cache.insert(key, result);
        result
    }

    /// The initial marking as a full SDD along the controller, like
    /// the `SDD(order, initializer)` constructor: every cell one arc
    /// (prime, successor), every place one arc ({value}, successor).
    /// All thinking, all forks free.
    pub fn initial_marking(&mut self) -> SddId {
        fn build_place(table: &mut Table, place: u64) -> SddId {
            let value = if place % 2 == 0 {
                u64::from(T)
            } else {
                u64::from(F)
            };
            let successor = if place % 2 == 0 {
                build_place(table, place + 1)
            } else {
                ONE
            };
            table.intern_flat(place, vec![(BTreeSet::from([value]), successor)])
        }
        fn build_cell(table: &mut Table, cell: u64) -> SddId {
            if cell == table.cells {
                return ONE;
            }
            let prime = build_place(table, 2 * cell);
            let successor = build_cell(table, cell + 1);
            table.intern_hier(cell, vec![(prime, successor)])
        }
        build_cell(self, 0)
    }
}

/// libsdd's `count_combinations`: the structural count fold over the
/// hierarchy, memoized by node. The |1| terminal counts 1 (the empty
/// suffix), the |0| terminal 0, a flat node sums |values| x
/// count(successor), a hierarchical node sums count(prime) x
/// count(successor).
pub fn count_combinations(table: &Table, ident: SddId) -> u128 {
    fn rec(table: &Table, ident: SddId, memo: &mut HashMap<SddId, u128>) -> u128 {
        if ident == ZERO {
            return 0;
        }
        if ident == ONE {
            return 1;
        }
        if let Some(count) = memo.get(&ident) {
            return *count;
        }
        let count = match table.get(ident) {
            Node::Flat { arcs, .. } => arcs
                .iter()
                .map(|(values, successor)| {
                    values.len() as u128 * rec(table, *successor, memo)
                })
                .sum(),
            Node::Hier { arcs, .. } => arcs
                .iter()
                .map(|(prime, successor)| {
                    rec(table, *prime, memo) * rec(table, *successor, memo)
                })
                .sum(),
        };
        memo.insert(ident, count);
        count
    }
    rec(table, ident, &mut HashMap::new())
}

/// A declared operation on the controller: the nodes it reads, the
/// nodes it writes, and the computation of the writes. The reads are
/// a conjunction (each read place's value must be in the accepted
/// set), the writes are assignments (the write computation of this
/// lane: one value per written place). An engine never guesses the
/// locality: it asks the operation.
#[derive(Clone, Debug)]
pub struct Op {
    /// The reads: (place, accepted values), a conjunction.
    reads: Vec<(u64, BTreeSet<u64>)>,
    /// The writes: (place, assigned value).
    writes: Vec<(u64, u64)>,
}

impl Op {
    /// The operation of a P/T event: the pre literals are the reads
    /// (singletons), the post literals are the writes (assignments).
    pub fn from_event(event: &Event) -> Op {
        Op {
            reads: event
                .pre
                .iter()
                .map(|(place, value)| (*place, BTreeSet::from([*value])))
                .collect(),
            writes: event.post.clone(),
        }
    }

    /// The declared reads: (place, accepted values).
    pub fn reads(&self) -> &[(u64, BTreeSet<u64>)] {
        &self.reads
    }

    /// The declared writes: (place, assigned value).
    pub fn writes(&self) -> &[(u64, u64)] {
        &self.writes
    }

    /// The declared support: the places read or written, sorted.
    pub fn support(&self) -> Vec<u64> {
        let mut places: BTreeSet<u64> = BTreeSet::new();
        for (place, _) in &self.reads {
            places.insert(*place);
        }
        for (place, _) in &self.writes {
            places.insert(*place);
        }
        places.into_iter().collect()
    }

    /// The top cell of the support: the shallowest cell where the
    /// operation must fire.
    pub fn top_cell(&self) -> u64 {
        self.support()
            .iter()
            .map(|place| *place / 2)
            .min()
            .expect("non-empty support")
    }

    /// Whether the support spans the seam of the ring: the first
    /// cell's fork and the last cell's fork.
    pub fn is_wrap(&self, cells: u64) -> bool {
        let support = self.support();
        support.contains(&1) && support.contains(&(2 * cells - 1))
    }
}

/// Per-level saturation work counters, the wrap (seam) operations
/// counted separately.
#[derive(Clone, Debug, Default)]
pub struct SaturationStats {
    /// Effective firings per cell.
    pub firings_per_level: Vec<u64>,
    /// Effective firings of the wrap (seam) operations.
    pub wrap_firings: u64,
}

/// The saturation engine: the consumer of the declared operations.
/// Each cell runs its own fixpoint over the node at its level: the
/// successors (deeper cells) are re-saturated after every pass, then
/// the operations whose declared top cell is this one fire, until the
/// node is stable.
struct Saturator<'table> {
    /// The table being saturated.
    table: &'table mut Table,
    /// The declared operations.
    ops: Vec<Op>,
    /// The operations to fire per cell (their declared top cell).
    ops_by_cell: Vec<Vec<usize>>,
    /// The per-(operation, node) fire cache.
    fire_cache: HashMap<(usize, SddId), SddId>,
    /// The per-(cell, node) fixpoint memo.
    sat_memo: HashMap<(u64, SddId), SddId>,
    /// The per-(node, place, values) read-cofactor memo. Applying a
    /// declared read is a pure function of the node, so a repeated
    /// application is a lookup, never a second descent. This is the
    /// hom evaluation cache of libsdd at node granularity; without it,
    /// an operation whose support spans the whole spine (the seam
    /// operations) walks the shared prefix as a tree, one visit per
    /// path, exponential in the spine depth.
    read_memo: HashMap<(SddId, u64, BTreeSet<u64>), SddId>,
    /// The per-(node, place, value) write-cofactor memo, same role.
    write_memo: HashMap<(SddId, u64, u64), SddId>,
    /// The effective firings per cell.
    firings_per_level: Vec<u64>,
    /// The effective firings of the wrap operations.
    wrap_firings: u64,
}

impl<'table> Saturator<'table> {
    /// Run the whole saturation from the initial marking.
    fn run(&mut self) -> SddId {
        let initial = self.table.initial_marking();
        self.saturate_cell(0, initial)
    }

    /// The sub-SDD of `ident` (at `level`) whose words have `place`'s
    /// value in `values`: the declared read, applied by descending the
    /// controller. Refinement keeps the arcs disjoint, no union
    /// needed. Memoized per (node, place, values).
    fn apply_read(
        &mut self,
        ident: SddId,
        level: Level,
        place: u64,
        values: &BTreeSet<u64>,
    ) -> SddId {
        if ident == ZERO {
            return ZERO;
        }
        if ident == ONE {
            unreachable!("read reached the |1| terminal mid-order");
        }
        let memo_key = (ident, place, values.clone());
        if let Some(hit) = self.read_memo.get(&memo_key) {
            return *hit;
        }
        let result = match (level, self.table.get(ident).clone()) {
            (Level::Cell(cell), Node::Hier { cell: node_cell, arcs }) => {
                debug_assert_eq!(cell, node_cell, "level and node disagree");
                if place / 2 == cell {
                    let mut new_arcs: Vec<(SddId, SddId)> = Vec::with_capacity(arcs.len());
                    for (prime, successor) in &arcs {
                        let new_prime =
                            self.apply_read(*prime, Level::Place(2 * cell), place, values);
                        if new_prime != ZERO {
                            new_arcs.push((new_prime, *successor));
                        }
                    }
                    self.table.intern_hier(cell, new_arcs)
                } else {
                    debug_assert!(place / 2 > cell, "read target not below the level");
                    let mut new_arcs: Vec<(SddId, SddId)> = Vec::with_capacity(arcs.len());
                    for (prime, successor) in &arcs {
                        let new_successor =
                            self.apply_read(*successor, Level::Cell(cell + 1), place, values);
                        if new_successor != ZERO {
                            new_arcs.push((*prime, new_successor));
                        }
                    }
                    self.table.intern_hier(cell, new_arcs)
                }
            }
            (Level::Place(current), Node::Flat { place: node_place, arcs }) => {
                debug_assert_eq!(current, node_place, "level and node disagree");
                if node_place == place {
                    let mut new_arcs: Vec<(BTreeSet<u64>, SddId)> =
                        Vec::with_capacity(arcs.len());
                    for (arc_values, successor) in &arcs {
                        let kept: BTreeSet<u64> =
                            arc_values.intersection(values).copied().collect();
                        if !kept.is_empty() {
                            new_arcs.push((kept, *successor));
                        }
                    }
                    self.table.intern_flat(node_place, new_arcs)
                } else {
                    debug_assert!(node_place < place, "read target not below the level");
                    let mut new_arcs: Vec<(BTreeSet<u64>, SddId)> =
                        Vec::with_capacity(arcs.len());
                    for (arc_values, successor) in &arcs {
                        let new_successor = self.apply_read(
                            *successor,
                            Level::Place(node_place + 1),
                            place,
                            values,
                        );
                        if new_successor != ZERO {
                            new_arcs.push((arc_values.clone(), new_successor));
                        }
                    }
                    self.table.intern_flat(node_place, new_arcs)
                }
            }
            _ => unreachable!("level kind and node kind disagree"),
        };
        self.read_memo.insert(memo_key, result);
        result
    }

    /// `ident` (at `level`) with `place` := `value` on every word: the
    /// declared write computation (assignment), applied by descending
    /// the controller. Arcs that collide after the assignment are
    /// merged by the n-ary union, never by a complement. Memoized
    /// per (node, place, value).
    fn apply_write(&mut self, ident: SddId, level: Level, place: u64, value: u64) -> SddId {
        if ident == ZERO {
            return ZERO;
        }
        if ident == ONE {
            unreachable!("write reached the |1| terminal mid-order");
        }
        let memo_key = (ident, place, value);
        if let Some(hit) = self.write_memo.get(&memo_key) {
            return *hit;
        }
        let result = match (level, self.table.get(ident).clone()) {
            (Level::Cell(cell), Node::Hier { cell: node_cell, arcs }) => {
                debug_assert_eq!(cell, node_cell, "level and node disagree");
                if place / 2 == cell {
                    // The target is in this cell's nested chain: the
                    // primes are rewritten per arc, the colliding
                    // pieces merge through the union.
                    let mut pieces: Vec<SddId> = Vec::with_capacity(arcs.len());
                    for (prime, successor) in &arcs {
                        let new_prime =
                            self.apply_write(*prime, Level::Place(2 * cell), place, value);
                        if new_prime != ZERO {
                            pieces.push(self.table.intern_hier(
                                cell,
                                vec![(new_prime, *successor)],
                            ));
                        }
                    }
                    self.table.sum(&pieces)
                } else {
                    debug_assert!(place / 2 > cell, "write target not below the level");
                    let mut new_arcs: Vec<(SddId, SddId)> = Vec::with_capacity(arcs.len());
                    for (prime, successor) in &arcs {
                        let new_successor =
                            self.apply_write(*successor, Level::Cell(cell + 1), place, value);
                        if new_successor != ZERO {
                            new_arcs.push((*prime, new_successor));
                        }
                    }
                    self.table.intern_hier(cell, new_arcs)
                }
            }
            (Level::Place(current), Node::Flat { place: node_place, arcs }) => {
                debug_assert_eq!(current, node_place, "level and node disagree");
                if node_place == place {
                    let mut pieces: Vec<SddId> = Vec::with_capacity(arcs.len());
                    for (_, successor) in &arcs {
                        pieces.push(self.table.intern_flat(
                            node_place,
                            vec![(BTreeSet::from([value]), *successor)],
                        ));
                    }
                    self.table.sum(&pieces)
                } else {
                    debug_assert!(node_place < place, "write target not below the level");
                    let mut new_arcs: Vec<(BTreeSet<u64>, SddId)> =
                        Vec::with_capacity(arcs.len());
                    for (arc_values, successor) in &arcs {
                        let new_successor = self.apply_write(
                            *successor,
                            Level::Place(node_place + 1),
                            place,
                            value,
                        );
                        if new_successor != ZERO {
                            new_arcs.push((arc_values.clone(), new_successor));
                        }
                    }
                    self.table.intern_flat(node_place, new_arcs)
                }
            }
            _ => unreachable!("level kind and node kind disagree"),
        };
        self.write_memo.insert(memo_key, result);
        result
    }

    /// Fire one operation on the node at its level: the reads refine
    /// (a conjunction), the writes then compute (the assignments) on
    /// the refined part only. The fired image is the caller's to
    /// union. Cached per (operation, node).
    fn fire(&mut self, op_index: usize, ident: SddId, level: Level) -> SddId {
        let key = (op_index, ident);
        if let Some(hit) = self.fire_cache.get(&key) {
            return *hit;
        }
        let (reads, writes) = {
            let op = &self.ops[op_index];
            (op.reads.clone(), op.writes.clone())
        };
        let mut fired = ident;
        for (place, values) in &reads {
            fired = self.apply_read(fired, level, *place, values);
            if fired == ZERO {
                break;
            }
        }
        if fired != ZERO {
            for (place, value) in &writes {
                fired = self.apply_write(fired, level, *place, *value);
                if fired == ZERO {
                    break;
                }
            }
        }
        self.fire_cache.insert(key, fired);
        fired
    }

    /// Saturate the node at `cell`'s level. One pass: re-saturate the
    /// successors (the deeper cells, their own fixpoints by
    /// recursion), then fire this cell's operations once each; repeat
    /// until a pass leaves the node unchanged. The fixpoint of a node
    /// is memoized: nodes are immutable and hash-consed.
    fn saturate_cell(&mut self, cell: u64, ident: SddId) -> SddId {
        if ident == ZERO || ident == ONE || cell >= self.table.cells {
            return ident;
        }
        let key = (cell, ident);
        if let Some(hit) = self.sat_memo.get(&key) {
            return *hit;
        }
        let mut result = ident;
        loop {
            // The successors are re-saturated after every pass, so
            // the states an operation pushes deeper are saturated
            // before the next firing round.
            let Node::Hier {
                cell: node_cell,
                arcs,
            } = self.table.get(result).clone()
            else {
                unreachable!("hier node expected");
            };
            debug_assert_eq!(cell, node_cell, "level and node disagree");
            let mut saturated_arcs: Vec<(SddId, SddId)> = Vec::with_capacity(arcs.len());
            for (prime, successor) in arcs {
                let new_successor = self.saturate_cell(cell + 1, successor);
                if new_successor != ZERO {
                    saturated_arcs.push((prime, new_successor));
                }
            }
            result = self.table.intern_hier(cell, saturated_arcs);
            let mut changed = false;
            let op_indices: Vec<usize> = self.ops_by_cell[cell as usize].clone();
            for op_index in op_indices {
                let fired = self.fire(op_index, result, Level::Cell(cell));
                if fired == ZERO || fired == result {
                    continue;
                }
                let merged = self.table.sum(&[result, fired]);
                if merged == result {
                    // The image is already covered: the union is
                    // idempotent for a subset, this changes nothing.
                    continue;
                }
                result = merged;
                self.firings_per_level[cell as usize] += 1;
                if self.ops[op_index].is_wrap(self.table.cells) {
                    self.wrap_firings += 1;
                }
                changed = true;
            }
            if !changed {
                break;
            }
        }
        self.sat_memo.insert(key, result);
        result
    }
}

/// Saturate the hierarchical SDD from the initial marking, without any
/// enumeration: the operations declare their controller nodes, the
/// engine fires them at the top cell of their support, bottom-up over
/// the spine. Returns the table, the root, and the stats.
pub fn saturate(events: &[Event], n: u64) -> (Table, SddId, SaturationStats) {
    let mut table = Table::philosophers(n);
    let ops: Vec<Op> = events.iter().map(Op::from_event).collect();
    let mut ops_by_cell: Vec<Vec<usize>> = vec![Vec::new(); n as usize];
    for (index, op) in ops.iter().enumerate() {
        ops_by_cell[op.top_cell() as usize].push(index);
    }
    let mut saturator = Saturator {
        table: &mut table,
        ops,
        ops_by_cell,
        fire_cache: HashMap::new(),
        sat_memo: HashMap::new(),
        read_memo: HashMap::new(),
        write_memo: HashMap::new(),
        firings_per_level: vec![0; n as usize],
        wrap_firings: 0,
    };
    let root = saturator.run();
    let stats = SaturationStats {
        firings_per_level: saturator.firings_per_level.clone(),
        wrap_firings: saturator.wrap_firings,
    };
    drop(saturator);
    (table, root, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interleaved_lane::{machine_count, philosophers_events, H};
    use std::collections::BTreeSet;

    #[test]
    fn saturate_matches_the_machine_oracle() {
        for n in [3u64, 4, 5, 6, 7, 8, 10, 12, 16] {
            let events = philosophers_events(n);
            let (table, root, _stats) = saturate(&events, n);
            assert_eq!(
                count_combinations(&table, root),
                machine_count(n as usize),
                "n = {n}"
            );
        }
    }

    #[test]
    fn saturate_is_deterministic() {
        let events = philosophers_events(6);
        let (first_table, first_root, _) = saturate(&events, 6);
        let (second_table, second_root, _) = saturate(&events, 6);
        // Canonical interning and ordered structures only: two runs
        // build the very same identifiers.
        assert_eq!(first_root, second_root);
        assert_eq!(first_table.len(), second_table.len());
        assert_eq!(
            count_combinations(&first_table, first_root),
            count_combinations(&second_table, second_root)
        );
    }

    #[test]
    fn the_storage_profile_is_pinned() {
        // The profile measured by the validated reference
        // implementation of this lane: linear, 51 nodes per cell
        // (the two terminals included). The previous lane needed
        // 5370 nodes at n = 8 for wrong counts; the bench harness
        // needs 40 there.
        for (n, expected) in [(8u64, 346usize), (16u64, 754usize)] {
            let events = philosophers_events(n);
            let (table, _root, _stats) = saturate(&events, n);
            assert_eq!(table.len(), expected, "n = {n}");
        }
    }

    #[test]
    fn operations_declare_their_controller_nodes() {
        let events = philosophers_events(4);
        let hungry = Op::from_event(&events[0]);
        assert_eq!(hungry.support(), vec![0]);
        assert_eq!(hungry.top_cell(), 0);
        assert_eq!(
            hungry.reads().to_vec(),
            vec![(0, BTreeSet::from([u64::from(T)]))]
        );
        assert_eq!(hungry.writes().to_vec(), vec![(0, u64::from(H))]);
        let take = Op::from_event(&events[1]);
        assert_eq!(take.support(), vec![0, 1, 3]);
        assert_eq!(take.top_cell(), 0);
        assert!(!take.is_wrap(4));
        // take_3 wraps around to the first cell's fork: its support
        // spans the seam, it must fire at the root.
        let seam_take = Op::from_event(&events[10]);
        assert_eq!(seam_take.support(), vec![1, 6, 7]);
        assert_eq!(seam_take.top_cell(), 0);
        assert!(seam_take.is_wrap(4));
    }

    #[test]
    fn the_union_merges_flat_arcs_with_equal_successors() {
        let mut table = Table::philosophers(1);
        let left = table.intern_flat(1, vec![(BTreeSet::from([0, 1]), ONE)]);
        let right = table.intern_flat(1, vec![(BTreeSet::from([1, 2]), ONE)]);
        let union = table.sum(&[left, right]);
        let Node::Flat { arcs, .. } = table.get(union) else {
            unreachable!("flat node expected");
        };
        assert_eq!(
            arcs.to_vec(),
            vec![(BTreeSet::from([0, 1, 2]), ONE)]
        );
    }

    #[test]
    fn the_union_refines_valuations_and_merges_successors() {
        let mut table = Table::philosophers(1);
        let fork_a = table.intern_flat(1, vec![(BTreeSet::from([0]), ONE)]);
        let fork_b = table.intern_flat(1, vec![(BTreeSet::from([1, 2]), ONE)]);
        let pc_a = table.intern_flat(0, vec![(BTreeSet::from([0, 1]), fork_a)]);
        let pc_b = table.intern_flat(0, vec![(BTreeSet::from([1, 2]), fork_b)]);
        let union = table.sum(&[pc_a, pc_b]);
        let Node::Flat { place, arcs } = table.get(union) else {
            unreachable!("flat node expected");
        };
        assert_eq!(*place, 0);
        // Value 1 is covered by both operands: its successor is the
        // union fork_a + fork_b (the full fork). Values 0 and 2 keep
        // their own successors. Three disjoint arcs.
        assert_eq!(arcs.len(), 3);
        assert_eq!(arcs[0], (BTreeSet::from([0]), fork_a));
        assert_eq!(arcs[2], (BTreeSet::from([2]), fork_b));
        let full_fork = arcs[1].1;
        let Node::Flat {
            place: fork_place,
            arcs: fork_arcs,
        } = table.get(full_fork)
        else {
            unreachable!("flat node expected");
        };
        assert_eq!(*fork_place, 1);
        assert_eq!(
            fork_arcs.to_vec(),
            vec![(BTreeSet::from([0, 1, 2]), ONE)]
        );
    }

    #[test]
    fn intersection_and_difference_are_exact_on_flat_nodes() {
        let mut table = Table::philosophers(1);
        let left = table.intern_flat(1, vec![(BTreeSet::from([0, 1]), ONE)]);
        let right = table.intern_flat(1, vec![(BTreeSet::from([1, 2]), ONE)]);
        let intersection = table.intersection(left, right);
        let Node::Flat { arcs, .. } = table.get(intersection) else {
            unreachable!("flat node expected");
        };
        assert_eq!(arcs.to_vec(), vec![(BTreeSet::from([1]), ONE)]);
        let difference = table.difference(left, right);
        let Node::Flat { arcs, .. } = table.get(difference) else {
            unreachable!("flat node expected");
        };
        assert_eq!(arcs.to_vec(), vec![(BTreeSet::from([0]), ONE)]);
    }

    #[test]
    fn the_initial_marking_is_one_marking() {
        let mut table = Table::philosophers(3);
        let initial = table.initial_marking();
        assert_eq!(count_combinations(&table, initial), 1);
    }
}
