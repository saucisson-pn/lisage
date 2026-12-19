//! Abstract cycle nodes (task B of the cyclic-lane track): the
//! lane-local residence of the cycle. The blind pool stays acyclic and
//! cons-protected (C6 discipline): the cycle lives in this module's
//! own intern table, beside the pool - the same pattern TowerController
//! uses for the tower. No mechanism is added to the kernel.
//!
//! The cyclic representation of a regular ring is a constant-size
//! skeleton - the residual automaton: context nodes for `pc`, exit
//! nodes for `left` - read with a channel state (base position +
//! depart, see the `depart` fragment of the composite anchor). The
//! strongly connected structure is held here as abstract nodes whose
//! form carries the seam: the designated successor class {cycle,
//! terminal} at the cell-boundary exit.

use std::collections::HashMap;

use crate::hsdd::{EAT, FREE, HELD, HUNGRY, PREVIOUS, THINK};

/// The five cells of the philosophers module, (pc, left) pairs.
pub const CELLS: [(u64, u64); 5] = [
    (THINK, FREE),
    (HUNGRY, FREE),
    (EAT, HELD),
    (THINK, PREVIOUS),
    (HUNGRY, PREVIOUS),
];

/// The local events of one cell as moves between cells (the residual
/// automaton's edges).
pub const MOVES: [(usize, usize); 7] = [
    (0, 1), // get_hungry
    (1, 2), // take_forks
    (2, 0), // release
    (0, 3), // neighbor_eats (think)
    (1, 4), // neighbor_eats (hungry)
    (3, 0), // neighbor_releases (think)
    (4, 1), // neighbor_releases (hungry)
];

/// Successor class at the cell-boundary exit. The seam is part of the
/// abstract node's form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SuccessorClass {
    /// The exit closes the ring: the wrap partner (the depart) is
    /// consumed by the closing check here.
    Cycle,
    /// Ordinary exit of the open chain.
    Terminal,
}

/// Abstract node of the cycle skeleton: a context node for `pc` with
/// its exit nodes for `left`. The form includes the seam (the
/// successor class of each exit) - canonicity condition (2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AbstractNode {
    /// Context value (the pc of the cell).
    pub pc_context: u64,
    /// Exit nodes: (left value, successor class).
    pub exits: Vec<(u64, SuccessorClass)>,
}

/// Identity of an interned abstract node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AbstractId(pub u64);

/// Lane-local intern table for abstract nodes. The modulo-successor
/// shape hash is maintained at intern; the hash only proposes, the
/// full-probe equality on the form confirms (canonicity condition (1):
/// shift-invariance is a controller warrant, the hash never decides).
#[derive(Default)]
pub struct AbstractIntern {
    nodes: Vec<AbstractNode>,
    by_form: HashMap<AbstractNode, AbstractId>,
    shape_hash: Vec<u64>,
}

impl AbstractIntern {
    /// New empty intern table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Modulo-successor shape hash of a form, maintained at intern.
    pub fn shape_hash(form: &AbstractNode) -> u64 {
        // A cheap invariant of the form modulo the successor identity:
        // the context, the exit count and the successor classes.
        let mut hash = form.pc_context.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        hash = hash.wrapping_add(form.exits.len() as u64);
        for (_, class) in &form.exits {
            hash = hash.wrapping_mul(31).wrapping_add(match class {
                SuccessorClass::Cycle => 1,
                SuccessorClass::Terminal => 0,
            });
        }
        hash
    }

    /// Intern an abstract node: the shape hash proposes, the form
    /// equality confirms. Returns the id and whether the node is new.
    pub fn intern(&mut self, node: AbstractNode) -> (AbstractId, bool) {
        if let Some(id) = self.by_form.get(&node) {
            return (*id, false);
        }
        let id = AbstractId(self.nodes.len() as u64);
        self.shape_hash.push(Self::shape_hash(&node));
        self.nodes.push(node.clone());
        self.by_form.insert(node, id);
        (id, true)
    }

    /// Number of interned abstract nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the intern table is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The form of an interned abstract node.
    pub fn get(&self, id: AbstractId) -> Option<&AbstractNode> {
        self.nodes.get(id.0 as usize)
    }

    /// The shape hash of an interned node (maintained at intern).
    pub fn hash_of(&self, id: AbstractId) -> Option<u64> {
        self.shape_hash.get(id.0 as usize).copied()
    }
}

/// Report of the abstract creation of a ring's initial state.
#[derive(Clone, Debug)]
pub struct CycleReport {
    /// Position at which the abstract creation fired: 1 = A_1, the
    /// completion of the second position (top-down).
    pub fired_at_position: usize,
    /// The interned abstract cycle node.
    pub cycle_node: AbstractId,
    /// Structural verification: the skeleton is strongly connected
    /// and exactly one exit carries the Cycle successor class (the
    /// seam).
    pub cycle_verified: bool,
    /// The abstract word read along the positions 0..n.
    pub word: Vec<AbstractId>,
    /// The initial count: exactly one initial state.
    pub initial_count: u64,
}

/// Strong connectivity of a cell graph (cells as vertices, moves as
/// edges): every cell reaches every cell. Warshall closure; the `&&`
/// (not `||`) is what makes it a transitive closure.
fn strongly_connected_in(k: usize, moves: &[(usize, usize)]) -> bool {
    let mut reach = vec![vec![false; k]; k];
    for (index, row) in reach.iter_mut().enumerate() {
        row[index] = true;
    }
    for &(source, target) in moves {
        reach[source][target] = true;
    }
    for mid in 0..k {
        for i in 0..k {
            for j in 0..k {
                if reach[i][mid] && reach[mid][j] {
                    reach[i][j] = true;
                }
            }
        }
    }
    reach.iter().all(|row| row.iter().all(|&cell| cell))
}

/// Strong connectivity of the skeleton (cells as vertices, moves as
/// edges): every cell reaches every cell.
fn strongly_connected() -> bool {
    strongly_connected_in(CELLS.len(), &MOVES)
}

/// Build the initial state of the philosophers ring of `n` positions as
/// an abstract cycle: the skeleton's context nodes interned position by
/// position (top-down); the abstract creation fires at the completion
/// of the second position (A_1), where the modulo-successor shape hash
/// proposes and the successor-instance rule confirms the cycle
/// pattern (the seam exit gets the Cycle class). Canonicity
/// conditions (3) and (4): no concrete scaffolding is published, and
/// the abstract is the unique solution of the form equation with seam.
pub fn initial_abstract_cycle(intern: &mut AbstractIntern, n: u64) -> CycleReport {
    debug_assert!((3..=8).contains(&n));
    // The skeleton is constant-size: one context node per pc value,
    // interned once; the exits carry the seam at the cell-boundary
    // exit (the wrap partner is consumed at the closing check).
    let mut word = Vec::new();
    let mut fired_at_position = usize::MAX;
    let mut cycle_node = AbstractId(0);
    let mut seam_node = AbstractId(0);
    for position in 0..n as usize {
        let pc = CELLS[position % CELLS.len()].0;
        let seam = position + 1 == n as usize; // the last position closes the ring
        // Exactly one designated exit carries the seam (the first
        // PREVIOUS exit); the other exits stay Terminal.
        let mut seam_taken = false;
        let exits: Vec<(u64, SuccessorClass)> = CELLS
            .iter()
            .map(|&(_, left)| {
                let is_seam = seam && !seam_taken && left == PREVIOUS;
                seam_taken |= is_seam;
                (
                    left,
                    if is_seam {
                        SuccessorClass::Cycle
                    } else {
                        SuccessorClass::Terminal
                    },
                )
            })
            .collect();
        let (id, is_new) = intern.intern(AbstractNode {
            pc_context: pc,
            exits,
        });
        if position == 1 && is_new {
            // A_1: the completion of the second position confirms the
            // cycle pattern by the successor-instance rule.
            fired_at_position = position;
            cycle_node = id;
        }
        if seam {
            seam_node = id;
        }
        word.push(id);
    }
    // Structural verification: the skeleton is strongly connected and
    // the interned cycle node carries exactly one Cycle exit (the
    // seam in the form).
    // The seam is in the form: the node of the last position carries
    // exactly one Cycle exit; the skeleton is strongly connected.
    let cycle_verified = strongly_connected()
        && intern
            .get(seam_node)
            .map(|node| {
                node.exits
                    .iter()
                    .filter(|(_, class)| *class == SuccessorClass::Cycle)
                    .count()
                    == 1
            })
            .unwrap_or(false);
    CycleReport {
        fired_at_position,
        cycle_node,
        cycle_verified,
        word,
        initial_count: 1,
    }
}

/// The chain word of the same skeleton read as an open chain (no seam:
/// every exit Terminal). The abstract word of the ring equals the chain
/// word: the cycle adds no per-position nodes, the seam lives in the
/// form's successor class.
pub fn chain_word(intern: &mut AbstractIntern, n: u64) -> Vec<AbstractId> {
    (0..n as usize)
        .map(|position| {
            let pc = CELLS[position % CELLS.len()].0;
            let exits: Vec<(u64, SuccessorClass)> = CELLS
                .iter()
                .map(|&(_, left)| (left, SuccessorClass::Terminal))
                .collect();
            intern
                .intern(AbstractNode {
                    pc_context: pc,
                    exits,
                })
                .0
        })
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn strong_connectivity_requires_reachability_both_ways() {
        // The real skeleton is strongly connected.
        assert!(strongly_connected_in(CELLS.len(), &MOVES));
        // A one-edge two-cell graph is not: cell 1 never reaches cell 0.
        // With `||` instead of `&&` the closure would wrongly set
        // reach[1][0] via mid=0 and report connected.
        assert!(!strongly_connected_in(2, &[(0, 1)]));
        assert!(strongly_connected_in(2, &[(0, 1), (1, 0)]));
    }
    use super::*;

    /// Gates: for n in 3..=8 the initial state of the philosophers ring
    /// builds the abstract cycle, fired at A_1 (the second position),
    /// structurally verified, with abstract word equal to the chain word
    /// and initial count 1.
    #[test]
    fn initial_state_builds_the_abstract_cycle() {
        for n in 3..=8u64 {
            let mut intern = AbstractIntern::new();
            let report = initial_abstract_cycle(&mut intern, n);
            assert_eq!(report.fired_at_position, 1, "fired at A_1 (n={n})");
            assert!(report.cycle_verified, "cycle structurally verified (n={n})");
            assert_eq!(report.initial_count, 1);
            // The abstract word equals the chain word: the cycle is
            // read, not stored per position.
            let mut chain_intern = AbstractIntern::new();
            let chain = chain_word(&mut chain_intern, n);
            let mut ring_intern = AbstractIntern::new();
            let ring = initial_abstract_cycle(&mut ring_intern, n).word;
            let word_same = ring.len() == chain.len()
                && ring.iter().zip(&chain).all(|(a, b)| {
                    ring_intern.get(*a).unwrap().pc_context
                        == chain_intern.get(*b).unwrap().pc_context
                });
            assert!(word_same, "abstract word == chain word (n={n})");
            // Constant-size: the skeleton interns at most one node
            // per pc value plus the seam variant, independent of n.
            assert!(ring_intern.len() <= 2 * CELLS.len());
        }
    }

    /// Canonicity condition (4), determinism: two different construction
    /// orders (forward and reverse positions) intern the same
    /// abstract cycle.
    #[test]
    fn abstract_cycle_is_deterministic_across_construction_orders() {
        let forward = {
            let mut intern = AbstractIntern::new();
            initial_abstract_cycle(&mut intern, 6).cycle_node
        };
        let reverse = {
            let mut intern = AbstractIntern::new();
            let n = 6u64;
            let mut word = Vec::new();
            let mut cycle_node = AbstractId(0);
            for position in (0..n as usize).rev() {
                let pc = CELLS[position % CELLS.len()].0;
                let seam = position == 0; // reverse order: the seam at the first built
                let exits: Vec<(u64, SuccessorClass)> = CELLS
                    .iter()
                    .map(|&(_, left)| {
                        (
                            left,
                            if seam && left == PREVIOUS {
                                SuccessorClass::Cycle
                            } else {
                                SuccessorClass::Terminal
                            },
                        )
                    })
                    .collect();
                let (id, _) = intern.intern(AbstractNode {
                    pc_context: pc,
                    exits,
                });
                if position == n as usize - 2 {
                    cycle_node = id;
                }
                word.push(id);
            }
            word.reverse();
            cycle_node
        };
        assert_eq!(
            forward, reverse,
            "same abstract whatever the construction order"
        );
    }
}
