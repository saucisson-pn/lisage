//! Cyclic charges (ADR-0114, step 3): the ring cells encoded as keys of
//! one level - the instantiation level of the tower, whose keys are the
//! position masks - under the cyclic group (Z_n, +) acting by rotation
//! of the positions. The keys of that level carry the group action, so
//! the R-section (keys face) fires on them: two masks in one rotation
//! orbit intern the same canonical node. The wrap seam between the
//! first and last positions is where R-fix designates, when a fixing
//! policy is served.
//!
//! Verification discipline (ADR-0114): the ring symmetry is verified on
//! the instance where the instance exists in the repository -
//! philosophers, whose explicit charge is rotation-equivariant by
//! construction, pinned by a test over the enumerated reachable space.
//! CircularTrains and Kanban have no PNML instance in this repository,
//! so their ring symmetry remains an unverified reading and is NOT
//! encoded here; it is recorded in the worklog as a known limit.

use std::collections::BTreeMap;

use lisage_core::arena::Arena;
use lisage_core::interface::Pool as _;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, CycleGroup, Fingerprint, Form, Level, NodeId,
};
use lisage_core::observer::NoOperationObserver;

use crate::hsdd::{DEFAULT_KEY, TowerKeys, build_module, count_ring, coupling, read_cells};

/// Nominal identity of the cyclic reading: data of the pool instance;
/// the computed fingerprint carries the group identity.
pub const CONTROLLER_ID_CYCLIC: ControllerId = ControllerId(0x4359_434C_4943_0001);

/// Flag bit marking the keys of the instantiation level: the group
/// action lives on those keys only - the keys of the module levels
/// carry no action and stay their own section (base neutral). The
/// encoding condition of ADR-0114: a group action on the keys of ONE
/// level.
pub const INSTANCE_FLAG: u64 = 1 << 63;

/// The cyclic group (Z_n, +) acting on the position masks of one
/// instantiation level: the argument is the rotation, the action
/// rotates the mask within the n positions.
#[derive(Clone, Copy, Debug)]
pub struct CyclicRotation {
    /// Number of positions of the ring.
    ring_size: u64,
}

impl CyclicRotation {
    /// The rotation group of a ring of `ring_size` positions.
    pub fn new(ring_size: u64) -> Self {
        assert!(ring_size > 0, "a ring has at least one position");
        CyclicRotation { ring_size }
    }

    /// The rotation of `argument` within the ring.
    fn normalized(&self, argument: i64) -> u64 {
        argument.rem_euclid(self.ring_size as i64) as u64
    }
}

impl CycleGroup for CyclicRotation {
    type Key = u64;
    type Argument = i64;

    fn identity(&self) -> u64 {
        // Structural identity: derived from the ring size, never from
        // a creation identifier.
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        "cyclic-rotation".hash(&mut hasher);
        self.ring_size.hash(&mut hasher);
        hasher.finish()
    }

    fn apply(&self, argument: &i64, key: &u64) -> u64 {
        // The action lives on the instantiation keys only: the flag
        // bit selects them, the rotation lives within the n positions
        // of the low bits - mask, rotate, mask again.
        if key & INSTANCE_FLAG == 0 {
            return *key;
        }
        let bound = 1u64 << self.ring_size;
        let mask = key & (bound - 1);
        let rotation = self.normalized(*argument);
        if rotation == 0 {
            *key
        } else {
            let rotated =
                ((mask << rotation) | (mask >> (self.ring_size - rotation))) & (bound - 1);
            INSTANCE_FLAG | rotated
        }
    }

    fn compose(&self, left: &i64, right: &i64) -> i64 {
        ((self.normalized(*left) + self.normalized(*right)) % self.ring_size) as i64
    }

    fn neutral(&self) -> i64 {
        0
    }

    fn is_neutral(&self, argument: &i64) -> bool {
        self.normalized(*argument) == 0
    }

    fn invert(&self, argument: &i64) -> Option<i64> {
        let normalized = self.normalized(*argument);
        Some(((self.ring_size - normalized) % self.ring_size) as i64)
    }

    fn section_arcs(&self, argument: &i64, arcs: &BTreeMap<u64, NodeId>) -> BTreeMap<u64, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }

    fn rebase(&self, arcs: &BTreeMap<u64, NodeId>) -> (i64, BTreeMap<u64, NodeId>) {
        // Convention of rebase_over: the returned base is the INVERSE of
        // the winning rotation, so the arena reads the stored image
        // through invert(base) = the winning rotation.
        let base = self.section_base(arcs);
        let winner = self.invert(&base).expect("Z_n is invertible");
        (base, self.section_arcs(&winner, arcs))
    }

    fn section_base(&self, arcs: &BTreeMap<u64, NodeId>) -> i64 {
        // PERF: streaming orbit scan - each candidate is compared as a
        // sorted Vec of (key, target), never collected into a BTreeMap.
        // Returns invert(winning rotation), per the rebase convention.
        if arcs.is_empty() {
            return 0;
        }
        let mut best: Option<(i64, Vec<(u64, NodeId)>)> = None;
        let mut candidate: Vec<(u64, NodeId)> = Vec::with_capacity(arcs.len());
        for rotation in 0..self.ring_size as i64 {
            candidate.clear();
            candidate.extend(
                arcs.iter()
                    .map(|(key, target)| (self.apply(&rotation, key), *target)),
            );
            candidate.sort();
            let better = match &best {
                None => true,
                Some((_, current)) => candidate < *current,
            };
            if better {
                best = Some((rotation, candidate.clone()));
            }
        }
        let winner = best.expect("the orbit is non-empty").0;
        self.invert(&winner).expect("Z_n is invertible")
    }
}

/// Controller of the cyclic charge: the tower reading with the cyclic
/// group designated on the instantiation level. The two reduction
/// toggles stay off (the HSDD-1 decision, unchanged); R-section is the
/// rule this lane exercises.
pub struct CyclicTowerController {
    keys: TowerKeys,
    group: CyclicRotation,
}

impl CyclicTowerController {
    /// Cyclic controller over a ring of `ring_size` positions.
    pub fn new(ring_size: u64) -> Self {
        CyclicTowerController {
            keys: TowerKeys,
            group: CyclicRotation::new(ring_size),
        }
    }
}

impl Controller for CyclicTowerController {
    type Key = u64;
    type Payload = bool;
    type Argument = i64;
    type Keys = TowerKeys;

    fn fingerprint(&self) -> Fingerprint {
        let collapse_active = false;
        let default_active = false;
        let generalized_absorption = false;
        Fingerprint::compose(
            collapse_active,
            default_active,
            generalized_absorption,
            Some(self.group.identity()),
            DEFAULT_KEY,
            None,
        )
    }

    fn keys(&self) -> &TowerKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        false
    }

    fn default_active(&self) -> bool {
        false
    }

    fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u64, Argument = i64>> {
        Some(&self.group)
    }
}

/// New pool for a cyclic charge over a ring of `ring_size` positions.
pub fn pool_cyclic(ring_size: u64) -> Arena<CyclicTowerController> {
    Arena::new(
        CONTROLLER_ID_CYCLIC,
        CyclicTowerController::new(ring_size),
        Box::new(NoOperationObserver),
    )
}

/// Builds the cyclic charge of the philosophers ring of `n` positions:
/// the shared module, the ring instantiation node, and its cardinal by
/// the structural fold. Returns (ring node, |R_n|).
pub fn cyclic_philosophers(n: u64) -> (NodeId, u64) {
    let mut pool = pool_cyclic(n);
    let anchor = Anchor(0);
    let module = build_module(&mut pool, anchor);
    let ring = pool.intern(
        anchor,
        Form::Node {
            level: Level(crate::hsdd::LEVEL_INSTANCE),
            arcs: ArcRun::from_pairs([(INSTANCE_FLAG | ((1u64 << n) - 1), module)]),
        },
    );
    let count = cyclic_count(&pool, module, n);
    (ring, count)
}

/// Structural fold of the cyclic charge: the cells of the shared
/// module coupled around the ring, counted by the circular trace.
fn cyclic_count<C>(pool: &Arena<C>, module: NodeId, n: u64) -> u64
where
    C: Controller<Key = u64, Payload = bool>,
    C::Keys: 'static,
    C::Argument: Clone,
{
    let cells = read_cells(pool, module).expect("the module reads as cells");
    count_ring(&coupling(&cells), n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hsdd::{LIMIT_POSITIONS, RING_COUNTS};
    use crate::philosophers::{self, Cell};
    use lisage_core::interface::Pool;

    #[test]
    fn the_rotation_group_obeys_the_group_laws() {
        let group = CyclicRotation::new(5);
        assert!(group.is_neutral(&0));
        assert!(group.is_neutral(&5));
        assert!(!group.is_neutral(&1));
        // apply by 2 then by 3 is apply by 0 (mod 5).
        let mask = INSTANCE_FLAG | 0b01011u64;
        let twice = group.apply(&group.compose(&2, &3), &mask);
        assert_eq!(twice, group.apply(&0, &mask));
        // The inverse undoes the rotation.
        let rotated = group.apply(&2, &mask);
        let inverse = group.invert(&2).expect("Z_n is invertible");
        assert_eq!(group.apply(&inverse, &rotated), mask);
        // rebase picks the lexicographically smallest rotation.
        let mut arcs = BTreeMap::new();
        arcs.insert(0b00110u64, NodeId(1));
        let (base, sectioned) = group.rebase(&arcs);
        let read_back = group.section_arcs(&base, &sectioned);
        assert_eq!(read_back, arcs, "the section reads back through the base");
    }

    #[test]
    fn the_philosophers_ring_symmetry_is_verified_by_construction() {
        // The encoding condition of ADR-0114: the keys of one level
        // carry a group action only if the charge is rotation-equivariant.
        // Verified on the instance: every rotated reachable state is
        // reachable.
        for size in 3..=5usize {
            let reachable = philosophers::reachability(size);
            for state in &reachable {
                let cells = philosophers::decode(state);
                let rotated: Vec<Cell> = cells.iter().copied().cycle().skip(1).take(size).collect();
                let rotated_state = philosophers::state(&rotated);
                assert!(
                    reachable.contains(&rotated_state),
                    "the reachable space of philosophers({size}) is rotation-closed"
                );
            }
        }
    }

    #[test]
    fn the_cyclic_lane_reproduces_the_golden_counts() {
        for (n, expected) in RING_COUNTS {
            let mut pool = pool_cyclic(*n);
            let anchor = Anchor(0);
            let module = build_module(&mut pool, anchor);
            let (_ring, count) = {
                let ring = pool.intern(
                    anchor,
                    Form::Node {
                        level: Level(crate::hsdd::LEVEL_INSTANCE),
                        arcs: ArcRun::from_pairs([(INSTANCE_FLAG | ((1u64 << n) - 1), module)]),
                    },
                );
                (ring, cyclic_count(&pool, module, *n))
            };
            assert_eq!(&count, expected, "|R_{n}| by the structural fold");
        }
    }

    #[test]
    fn rotated_masks_share_one_canonical_node() {
        // R-section, keys face: two masks in one rotation orbit intern
        // the same node - the orbit sharing the cyclic charge claims.
        let n = 6u64;
        let mut pool = pool_cyclic(n);
        let anchor = Anchor(0);
        let module = build_module(&mut pool, anchor);
        let mask = INSTANCE_FLAG | 0b000110u64;
        let group = CyclicRotation::new(n);
        let rotated = group.apply(&2, &mask);
        let first = pool.intern(
            anchor,
            Form::Node {
                level: Level(crate::hsdd::LEVEL_INSTANCE),
                arcs: ArcRun::from_pairs([(mask, module)]),
            },
        );
        let second = pool.intern(
            anchor,
            Form::Node {
                level: Level(crate::hsdd::LEVEL_INSTANCE),
                arcs: ArcRun::from_pairs([(rotated, module)]),
            },
        );
        assert_eq!(first, second, "one canonical node per rotation orbit");
        assert!(n <= LIMIT_POSITIONS);
    }
}
