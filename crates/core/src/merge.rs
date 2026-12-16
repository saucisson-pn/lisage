//! The merge of independent pools (M2-17, issue #29, ADR-0113,
//! draft): the pools stay single-threaded and independent - one pool
//! per thread, no shared mutable storage, no lock in the kernel - and
//! the merge is the single combination point: the forms reachable
//! from given roots of a source pool are interned into a target pool,
//! children first, through the reduction chain, so the landed forms
//! are the canonic reduced forms whatever the construction history of
//! the source (C1: the unique table keys on the reduced form).
//!
//! The contract, pinned by the tests of this module and by the
//! multi-thread equivalence harness (crates/core/tests):
//!
//! - Deterministic: the walk is a depth-first post-order in the arc
//!   order, and the identifier remap is built bottom-up, one entry
//!   per distinct reachable source form.
//! - Idempotent and additive: merging a subdiagram the target already
//!   holds lands nothing new (the interning hits the unique table),
//!   and merging the same source twice returns the same remap.
//! - Acyclic by construction: the intern-only arena cannot close a
//!   cycle (disclosed at M2-12), so the walk terminates; the traversal
//!   is iterative (explicit stack), no recursion-depth limit.
//! - Anchor-blind nodes: the forms are interned at the given anchor,
//!   which feeds only the emitted handles - the node identity is
//!   anchor-independent (C1: canonicity migrates to the handle).

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::hash::Hash;

use crate::arena::Arena;
use crate::interface::{Anchor, ArcRun, Controller, Form, NodeId, Pool, PoolError};

/// Outcome of a merge: the remapped roots, the identifier remap and
/// the landing counts.
#[derive(Clone, Debug)]
pub struct MergeOutcome {
    /// Remapped roots, in the order of the submitted roots.
    pub roots: Vec<NodeId>,
    /// Identifier remap: source node to target node, one entry per
    /// distinct reachable source form.
    pub remap: BTreeMap<NodeId, NodeId>,
    /// Distinct reachable forms of the source (one remap entry each).
    pub visited: usize,
    /// Forms newly interned into the target by the merge.
    pub interned: usize,
    /// Reachable forms the target already held: shared subdiagrams
    /// land once, the merge is idempotent (C1).
    pub shared: usize,
}

/// One step of the iterative post-order walk: children before
/// parents, no recursion.
enum Step {
    /// Discover the form of a source node.
    Enter(NodeId),
    /// Rebuild and intern a node whose children are remapped.
    Leave(NodeId),
}

/// Merge the forms of `source` reachable from `roots` into `target`,
/// interning at `anchor`. Returns the remapped roots, the full
/// identifier remap and the landing counts, or the first
/// [`PoolError`] of the walk (an unreachable node of the source).
///
/// The source and the target must carry controllers of the same
/// reading configuration (the same `Fingerprint` axes): the merge
/// interns the resolved source forms, so two pools with different
/// configurations would land different canonic forms - the caller
/// owns the configuration pairing.
pub fn merge_reachable<C: Controller>(
    target: &mut Arena<C>,
    source: &Arena<C>,
    roots: &[NodeId],
    anchor: Anchor,
) -> Result<MergeOutcome, PoolError>
where
    C::Keys: 'static,
    C::Payload: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    C::Key: Clone + Eq + Hash + Ord + Debug + Send + Sync,
    C::Argument: Clone + Send + Sync,
{
    let before = Pool::node_count(target);
    let mut remap: BTreeMap<NodeId, NodeId> = BTreeMap::new();
    let mut stack: Vec<Step> = roots.iter().rev().map(|&node| Step::Enter(node)).collect();
    while let Some(step) = stack.pop() {
        match step {
            Step::Enter(node) => {
                // Already landed: the walk never revisits a form.
                if remap.contains_key(&node) {
                    continue;
                }
                match Pool::resolve(source, node)? {
                    Form::Terminal(payload) => {
                        let landed = Pool::intern(target, anchor, Form::Terminal(payload));
                        remap.insert(node, landed);
                    }
                    Form::Node { arcs, .. } => {
                        stack.push(Step::Leave(node));
                        // Children first, in the arc order: collected
                        // then reversed, the opaque run iterator is
                        // not double-ended.
                        let children: Vec<NodeId> = arcs.iter().map(|(_, child)| *child).collect();
                        for child in children.iter().rev() {
                            stack.push(Step::Enter(*child));
                        }
                    }
                }
            }
            Step::Leave(node) => {
                // Every child is in the remap: rebuild and land.
                let form = Pool::resolve(source, node)?;
                let landed = Pool::intern(target, anchor, remap_form(form, &remap)?);
                remap.insert(node, landed);
            }
        }
    }
    let visited = remap.len();
    let interned = Pool::node_count(target).saturating_sub(before);
    Ok(MergeOutcome {
        roots: roots.iter().map(|node| remap[node]).collect(),
        remap,
        visited,
        interned,
        shared: visited.saturating_sub(interned),
    })
}

/// Remap the targets of a resolved form through the identifier
/// remap. The arcs are rebuilt through the storage port as a sorted
/// run; the interning chain normalizes the family (MEM-12) back to
/// the canonic one, so the landed form is the canonic form.
fn remap_form<K, P>(
    form: Form<K, P>,
    remap: &BTreeMap<NodeId, NodeId>,
) -> Result<Form<K, P>, PoolError>
where
    K: Clone + Ord + Hash + Debug + Send + Sync,
{
    match form {
        Form::Terminal(payload) => Ok(Form::Terminal(payload)),
        Form::Node { level, arcs } => {
            let pairs = arcs
                .iter()
                .map(|(key, child)| {
                    let landed = remap
                        .get(child)
                        .copied()
                        .ok_or(PoolError::UnknownNode(*child))?;
                    Ok((key.clone(), landed))
                })
                .collect::<Result<Vec<(K, NodeId)>, PoolError>>()?;
            Ok(Form::Node {
                level,
                arcs: ArcRun::from_pairs(pairs),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::{ControllerId, Fingerprint, KeyAlgebra, Level};
    use crate::observer::NoOperationObserver;

    /// Key algebra of the merge universe: three keys, default 0.
    struct MergeKeys;

    impl KeyAlgebra for MergeKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key % 3
        }

        fn cardinality(&self, _level: Level) -> u64 {
            3
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// Conventional reading controller over the merge universe: no
    /// collapse (a unanimous node stays a node, the chain keeps its
    /// shape), the default reduction active, no designated group, no
    /// fixing seam.
    struct MergeController;

    impl Controller for MergeController {
        type Key = u8;
        type Payload = bool;
        type Argument = i64;
        type Keys = MergeKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(false, false, false, None, 0, None)
        }

        fn keys(&self) -> &MergeKeys {
            &MergeKeys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    /// A fresh pool over the merge universe.
    fn fresh() -> Arena<MergeController> {
        Arena::new(
            ControllerId(0),
            MergeController,
            Box::new(NoOperationObserver),
        )
    }

    /// A chain of `depth` nodes over the merge universe, one node per
    /// height, the accept terminal at the leaf. The bottom node reads
    /// accept / reject / reject: a unanimous node would collapse into
    /// its target, so the bottom needs two distinct terminals to keep
    /// its shape.
    fn chain(pool: &mut Arena<MergeController>, depth: u32) -> NodeId {
        let accept = pool.intern(Anchor(0), Form::Terminal(true));
        node_at(pool, depth, accept)
    }

    /// The node of the chain at `height`: the child above on keys 1
    /// and 2, the accept terminal on key 0; the bottom node reads the
    /// reject terminal on keys 1 and 2 instead of the child (which is
    /// the accept terminal itself - a unanimous node collapses).
    fn node_at(pool: &mut Arena<MergeController>, height: u32, accept: NodeId) -> NodeId {
        if height == 0 {
            return accept;
        }
        if height == 1 {
            let reject = pool.intern(Anchor(0), Form::Terminal(false));
            return pool.intern(
                Anchor(0),
                Form::Node {
                    level: Level(1),
                    arcs: ArcRun::from_pairs([(0u8, accept), (1u8, reject), (2u8, reject)]),
                },
            );
        }
        let child = node_at(pool, height - 1, accept);
        pool.intern(
            Anchor(0),
            Form::Node {
                level: Level(height),
                arcs: ArcRun::from_pairs([(0u8, accept), (1u8, child), (2u8, child)]),
            },
        )
    }

    /// True when the two pools hold the same forms from their roots:
    /// terminals equal in payload, nodes equal in level and in arcs,
    /// walked pairwise.
    fn same_forms(
        left: &Arena<MergeController>,
        left_node: NodeId,
        right: &Arena<MergeController>,
        right_node: NodeId,
        seen: &mut BTreeMap<(NodeId, NodeId), ()>,
    ) -> bool {
        if seen.insert((left_node, right_node), ()).is_some() {
            return true;
        }
        let left_form = left.resolve(left_node).expect("the left node resolves");
        let right_form = right.resolve(right_node).expect("the right node resolves");
        match (left_form, right_form) {
            (Form::Terminal(left_payload), Form::Terminal(right_payload)) => {
                left_payload == right_payload
            }
            (
                Form::Node {
                    level: left_level,
                    arcs: left_arcs,
                },
                Form::Node {
                    level: right_level,
                    arcs: right_arcs,
                },
            ) => {
                if left_level != right_level {
                    return false;
                }
                let left_pairs: Vec<(u8, NodeId)> = left_arcs
                    .iter()
                    .map(|(key, target)| (*key, *target))
                    .collect();
                let right_pairs: Vec<(u8, NodeId)> = right_arcs
                    .iter()
                    .map(|(key, target)| (*key, *target))
                    .collect();
                left_pairs.len() == right_pairs.len()
                    && left_pairs.iter().zip(right_pairs.iter()).all(
                        |((left_key, left_target), (right_key, right_target))| {
                            left_key == right_key
                                && same_forms(left, *left_target, right, *right_target, seen)
                        },
                    )
            }
            _ => false,
        }
    }

    /// The merge lands each reachable form once, the remap is
    /// injective, and the landed forms are the source forms.
    #[test]
    fn test_the_merge_lands_the_source_forms() {
        let mut source = fresh();
        let root = chain(&mut source, 6);
        let mut target = fresh();
        let outcome = merge_reachable(&mut target, &source, &[root], Anchor(0))
            .expect("the chain merges into the fresh pool");
        assert_eq!(outcome.roots, vec![outcome.remap[&root]]);
        // The chain plus the two terminals: every reachable form. The
        // fresh target pre-interns the default terminal (the reject),
        // so that one is shared, not re-landed.
        assert_eq!(outcome.visited, 8);
        assert_eq!(outcome.interned, 7);
        assert_eq!(outcome.shared, 1);
        // The remap is injective: distinct source forms land apart.
        let mut landed: Vec<NodeId> = outcome.remap.values().copied().collect();
        landed.sort();
        landed.dedup();
        assert_eq!(landed.len(), outcome.remap.len());
        // The landed forms are the source forms.
        let mut seen = BTreeMap::new();
        assert!(same_forms(
            &source,
            root,
            &target,
            outcome.roots[0],
            &mut seen
        ));
    }

    /// The merge is idempotent: merging the same source twice lands
    /// nothing new and returns the same remap (C1).
    #[test]
    fn test_the_merge_is_idempotent() {
        let mut source = fresh();
        let root = chain(&mut source, 5);
        let mut target = fresh();
        let first = merge_reachable(&mut target, &source, &[root], Anchor(0))
            .expect("the first merge lands");
        let count_after_first = Pool::node_count(&target);
        let second = merge_reachable(&mut target, &source, &[root], Anchor(0))
            .expect("the second merge lands");
        assert_eq!(second.interned, 0, "the second merge lands nothing");
        assert_eq!(second.shared, second.visited);
        assert_eq!(Pool::node_count(&target), count_after_first);
        assert_eq!(second.remap, first.remap);
    }

    /// A shared subdiagram lands once: the target that already holds
    /// the bottom of the chain shares it instead of re-interning it.
    #[test]
    fn test_a_shared_subdiagram_lands_once() {
        let mut source = fresh();
        let root = chain(&mut source, 4);
        // The target pre-holds the shared bottom of the chain: the
        // accept terminal and the height-1 node, built the same way.
        let mut target = fresh();
        let preheld = chain(&mut target, 1);
        let outcome = merge_reachable(&mut target, &source, &[root], Anchor(0))
            .expect("the merge lands over the shared bottom");
        // The two terminals and the height-1 node are shared, the rest
        // lands.
        assert_eq!(outcome.visited, 6);
        assert_eq!(outcome.shared, 3);
        assert_eq!(outcome.interned, 3);
        // The pre-held node is one of the landed nodes.
        assert!(
            outcome.remap.values().any(|landed| *landed == preheld),
            "the pre-held node is the landed one"
        );
    }

    /// An unreachable root fails typed, never silently.
    #[test]
    fn test_an_unreachable_root_fails_typed() {
        let source = fresh();
        let mut target = fresh();
        let error = merge_reachable(&mut target, &source, &[NodeId(9999)], Anchor(0))
            .expect_err("the unknown root fails");
        assert!(matches!(error, PoolError::UnknownNode(NodeId(9999))));
    }
}
