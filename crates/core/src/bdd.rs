//! Classic BDD instance over the pool (M2-16, issue #28, statement
//! C6): ordered boolean variables, level l decides variable l, the
//! arcs 0/1 always explicit - R-absorb stays inactive, only
//! R-transparent (the unanimous form under the coverage guard, the
//! rule that absorbs the old R-collapse) and R-share (hash-consing)
//! apply. This is the reference reading of identical reproduction:
//! the node count of a boolean function must be identical across
//! any independent BDD witness - the internal mini-BDD witness of
//! `lisage-bench`, the containerized CUDD, Sylvan, OxiDD and
//! libDDD witnesses of M2-15 (issue #27, ADR-0107).
//!
//! Re-carried from the original repository (its classic BDD
//! controller): the controller adapts to the amended contract - the
//! default designation is a canonical key of the level (never an
//! option), the fingerprint is computed (never a per-type constant),
//! and the nominal identity is data of the pool instance.

use std::collections::{BTreeMap, BTreeSet};

use lisage_algebra::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
    PoolError,
};

use crate::arena::Arena;
use crate::observer::NoOperationObserver;

/// Cardinality of a BDD level: the two arcs 0 (low) and 1 (high).
pub const CARDINALITY_BDD: u64 = 2;

/// Minimum thread budget of the parallel lane: below it the lane
/// falls back to the sequential compiler - the measurement lane
/// never owes its correctness to a thread count.
const MINIMUM_PARALLEL_THREADS: usize = 2;

/// Key algebra of a classic BDD over `number_variables` variables:
/// level l is variable l, `Val(l) = {0, 1}`. The designated default
/// key is 0 - designated and never active in this reading (the
/// controller keeps R-absorb off, the arcs stay explicit).
#[derive(Clone)]
pub struct BddKeys {
    number_variables: u32,
}

impl BddKeys {
    /// Key algebra for `number_variables` ordered variables 0..n-1.
    pub fn new(number_variables: u32) -> Self {
        BddKeys { number_variables }
    }

    /// Number of variables of the BDD.
    pub fn number_variables(&self) -> u32 {
        self.number_variables
    }
}

impl KeyAlgebra for BddKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, _level: Level) -> u64 {
        CARDINALITY_BDD
    }

    fn default(&self, _level: Level) -> u8 {
        0
    }

    fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
        (u64::from(*key) < CARDINALITY_BDD).then_some(u64::from(*key))
    }

    fn unrank(&self, _level: Level, rank: u64) -> Option<u8> {
        (rank < CARDINALITY_BDD).then_some(rank as u8)
    }

    fn sweep_levels(&self) -> u32 {
        self.number_variables
    }
}

/// Classic BDD controller (M2-16, issue #28): boolean payload, the
/// 0/1 arcs always explicit. R-transparent stays active - the
/// unanimous form over a covered level is the classic collapse of a
/// constant subfunction; R-absorb stays inactive - the designated
/// key of a level is data of the reading, never an absorbed arc; no
/// designated group, no fixing seam.
pub struct BddController {
    keys: BddKeys,
}

impl BddController {
    /// Controller for `number_variables` ordered variables 0..n-1.
    pub fn new(number_variables: u32) -> Self {
        BddController {
            keys: BddKeys::new(number_variables),
        }
    }
}

impl Controller for BddController {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = BddKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(
            true,
            false,
            false,
            None,
            u64::from(self.keys.default(Level(0))),
            None,
        )
    }

    fn keys(&self) -> &BddKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        false
    }
}

/// Compiles a truth table into a classic BDD by top-down Shannon
/// expansion: the root sits at level 0, level l decides variable l.
/// `table[a]` is the value of the function on the assignment `a`
/// (bit l of `a` = variable l); the length must be `2^n`.
pub fn compiler_bdd<P>(
    pool: &mut P,
    anchor: Anchor,
    number_variables: u32,
    table: &[bool],
) -> NodeId
where
    P: Pool<Key = u8, Payload = bool>,
{
    assert_eq!(
        table.len(),
        1usize << number_variables,
        "truth table of size 2^n (internal invariant)"
    );
    shannon(pool, anchor, Level(0), table, 0, number_variables)
}

/// Shannon expansion: `table` is indexed by the bits of the
/// variables `level.0..n` (bit l of the index = variable l); the
/// sub-table of the current variable is the strided window
/// `(table, offset, stride)` - PERF-2 of the original repository,
/// no half-table copy per level: arc 0 reads `offset`, arc 1 reads
/// `offset + stride`. The stride is not threaded through the
/// recursion: it is derived from the level itself, `1 << level.0`,
/// so at `Level(l)` it is exactly `1 << l` - the root window is
/// `(0, 1)` and the stride doubles per level, never a halving -
/// and the terminal sits at the level past the last variable,
/// `Level(number_variables)`, where the stride would equal
/// `table.len()`.
/// Concretely, over an 8-entry table the `Level(2)` window has
/// stride 4: the node reads `table[offset]` on arc 0 and
/// `table[offset + 4]` on arc 1. Public for the parallel lane
/// (M11-2, issue #161): the windowed expansion is the unit the
/// independent shard pools run.
pub fn shannon<P>(
    pool: &mut P,
    anchor: Anchor,
    level: Level,
    table: &[bool],
    offset: usize,
    number_variables: u32,
) -> NodeId
where
    P: Pool<Key = u8, Payload = bool>,
{
    let stride = 1usize << level.0;
    if level.0 == number_variables {
        return pool.intern(anchor, Form::Terminal(table[offset]));
    }
    let low = shannon(
        pool,
        anchor,
        Level(level.0 + 1),
        table,
        offset,
        number_variables,
    );
    let high = shannon(
        pool,
        anchor,
        Level(level.0 + 1),
        table,
        offset + stride,
        number_variables,
    );
    pool.intern(
        anchor,
        Form::Node {
            level,
            arcs: ArcRun::from_pairs([(0, low), (1, high)]),
        },
    )
}

/// Compiles a truth table into a classic BDD over independent
/// pools (M11-2, issue #161): the top `split` variables partition
/// the table into `2^split` disjoint shards (`split` is the log2
/// of `threads`, at least one split level, never beyond the
/// table). Shard `s` runs `shannon` at `Level(split)` with
/// offset `s` - the stride `1 << split` is derived from the level
/// inside `shannon` itself - which is the same window the
/// sequential expansion reaches at `Level(split)` along the path
/// spelling `s`, because there the offset has accumulated exactly
/// `s` (bit l of the path is arc `(s >> l) & 1`, adding `1 << l`
/// each time); concretely, over an 8-entry table with `split = 2`,
/// shard 0's `Level(2)` node reads `table[0]` and `table[4]`, the
/// same pair the sequential all-zero path reads. Shard `s`
/// therefore covers
/// exactly the indices `s + k·(1 << split)` and two shards share no
/// index. Every shard is built on its own pool by the same windowed
/// [`shannon`] expansion, merged into `pool` by
/// [`crate::merge::merge_reachable`], then the split levels are
/// combined back, low arc first. The canonic result never
/// changes: the merged and combined forms are the sequential
/// compiler's forms, the counts are identical by construction
/// (the tests of the lane pin them equal), only the construction
/// wall-clock is parallel. A budget under two threads or a split
/// that covers the whole table falls back to the sequential
/// compiler - the measurement lane never owes its correctness to a
/// thread count.
pub fn compiler_bdd_parallel(
    pool: &mut Arena<BddController>,
    anchor: Anchor,
    number_variables: u32,
    table: &[bool],
    threads: usize,
) -> NodeId {
    assert_eq!(
        table.len(),
        1usize << number_variables,
        "truth table of size 2^n (internal invariant)"
    );
    let variables = usize::try_from(number_variables).expect("the variable count fits");
    let split = if threads >= MINIMUM_PARALLEL_THREADS {
        threads.ilog2() as usize
    } else {
        0
    };
    if split == 0 || split >= variables {
        return compiler_bdd(pool, anchor, number_variables, table);
    }
    let shards = 1usize << split;
    let shard_roots = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..shards)
            .map(|shard| {
                scope.spawn(move || build_shard(number_variables, table, anchor, split, shard))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("the shard thread lands"))
            .collect::<Vec<_>>()
    });
    let mut roots: Vec<NodeId> = Vec::with_capacity(shards);
    for (shard_pool, shard_root) in shard_roots {
        let merged = crate::merge::merge_reachable(pool, &shard_pool, &[shard_root], anchor)
            .expect("the shard merges into the measurement pool");
        roots.push(merged.roots[0]);
    }
    // The split levels combine back, low arc first: bit b of the
    // shard index is variable b - the same bit order as the table
    // index - so at level b the parent takes the shard with bit b
    // clear at arc 0 and the one with bit b set at arc 1 - from the
    // highest split level down to the root.
    let mut level = split as u32;
    while level > 0 {
        level -= 1;
        let pair = 1usize << level;
        let mut combined: Vec<NodeId> = Vec::with_capacity(roots.len() / 2);
        for index in 0..roots.len() {
            if index & pair != 0 {
                continue;
            }
            let (low, high) = (roots[index], roots[index + pair]);
            combined.push(pool.intern(
                anchor,
                Form::Node {
                    level: Level(level),
                    arcs: ArcRun::from_pairs([(0, low), (1, high)]),
                },
            ));
        }
        roots = combined;
    }
    roots[0]
}

/// Builds one shard on its own pool. The shard's window is the one
/// the sequential expansion itself reaches at `Level(split)` along
/// the path that spells the shard index: bit l of the shard index
/// is variable l, so following arc `(shard >> l) & 1` from the
/// root accumulates exactly `shard` in the offset, and [`shannon`]
/// derives the stride `1 << split` from the level itself (over an
/// 8-entry table at `split = 2`: shard 1 starts at offset 1 with
/// stride 4). Two shards share no index: bit l of an index is
/// variable l, and the shard indices differ in some bit below
/// `split`.
fn build_shard(
    number_variables: u32,
    table: &[bool],
    anchor: Anchor,
    split: usize,
    shard: usize,
) -> (Arena<BddController>, NodeId) {
    let mut shard_pool = Arena::new(
        ControllerId(0),
        BddController::new(number_variables),
        Box::new(NoOperationObserver),
    );
    let root = shannon(
        &mut shard_pool,
        anchor,
        Level(split as u32),
        table,
        shard,
        number_variables,
    );
    (shard_pool, root)
}

/// Counts the distinct nodes reachable from `root`, terminals
/// included - the cross-check value every BDD witness computes on
/// the same function. Generic over the pool port: the sentential
/// installations of `lisage-bench` count their fragments through
/// this walk. A reachable node that fails to resolve is the pool's
/// typed error, propagated - never read as a leaf.
pub fn count_nodes<P>(pool: &P, root: NodeId) -> Result<u64, PoolError>
where
    P: Pool,
{
    let mut visit = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !visit.insert(node) {
            continue;
        }
        if let Form::Node { arcs, .. } = pool.resolve(node)? {
            stack.extend(arcs.iter().map(|(_, target)| *target));
        }
    }
    Ok(visit.len() as u64)
}

/// Evaluates the BDD on an assignment (bit l = variable l). A
/// missing arc is a broken path: the compiled tables store both
/// spellings, the walk reports the hole rather than inventing a
/// reading.
pub fn evaluate<P>(pool: &P, root: NodeId, assignment: u64) -> Result<bool, PoolError>
where
    P: Pool<Key = u8, Payload = bool>,
{
    let mut node = root;
    loop {
        match pool.resolve(node)? {
            Form::Terminal(payload) => return Ok(payload),
            Form::Node { level, arcs } => {
                let bit = ((assignment >> level.0) & 1) as u8;
                node = *arcs.get(&bit).ok_or(PoolError::UnknownNode(node))?;
            }
        }
    }
}

/// Number of satisfying assignments of the compiled function - the
/// cross-counting companion of the node count (the second value the
/// witness harness pins). Dynamic programming over the reachable
/// nodes, level gaps included: the chain collapses unanimous forms,
/// so an arc may land several levels below its parent and the root
/// itself may sit below level zero - the crossed and leading
/// variables stay free and weigh their completions, so the walk
/// stays correct for every reading of the pool whatever the chain
/// collapsed.
pub fn count_satisfying<P>(pool: &P, root: NodeId, number_variables: u32) -> Result<u64, PoolError>
where
    P: Pool<Key = u8, Payload = bool>,
{
    let mut memo = BTreeMap::new();
    let counted = satisfying(pool, root, number_variables, &mut memo)?;
    // The leading gap: a terminal sits, by the same convention as the
    // arc gaps, at the level past the last variable.
    let leading = match pool.resolve(root)? {
        Form::Terminal(_) => number_variables,
        Form::Node { level, .. } => level.0,
    };
    Ok(counted << leading)
}

/// One node of the satisfaction fold (memoized on the node: the
/// pool shares, the fold follows): the satisfying assignments of the
/// variables at and below the node's level. An arc onto a child
/// weighs the completions of the variables it crossed - a child at
/// level l' behind a parent at level l frees the variables of
/// `(l, l')`, a terminal child sits at the level `number_variables`.
fn satisfying<P>(
    pool: &P,
    node: NodeId,
    number_variables: u32,
    memo: &mut BTreeMap<NodeId, u64>,
) -> Result<u64, PoolError>
where
    P: Pool<Key = u8, Payload = bool>,
{
    if let Some(counted) = memo.get(&node) {
        return Ok(*counted);
    }
    let counted = match pool.resolve(node)? {
        Form::Terminal(payload) => u64::from(payload),
        Form::Node { level, arcs } => {
            // Children sit strictly below their parent: the compiler
            // interns bottom-up and the chain never lifts a target.
            let mut total = 0u64;
            for (_, target) in arcs.iter() {
                let child_level = match pool.resolve(*target)? {
                    Form::Terminal(_) => number_variables,
                    Form::Node { level, .. } => level.0,
                };
                let crossed = 1u64 << (child_level - level.0 - 1);
                total += crossed * satisfying(pool, *target, number_variables, memo)?;
            }
            total
        }
    };
    memo.insert(node, counted);
    Ok(counted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;

    /// The rank of a key is its own value below the cardinality and
    /// absent at or above it (pins the `< CARDINALITY_BDD` guards of
    /// `rank` and `unrank` against the `>` and `<=` mutants, which
    /// would read key 0 as absent and the cardinality as present).
    #[test]
    fn the_rank_of_a_key_is_its_value_below_the_cardinality() {
        let keys = BddKeys::new(2);
        assert_eq!(keys.rank(Level(0), &0), Some(0));
        assert_eq!(keys.rank(Level(0), &1), Some(1));
        assert_eq!(keys.rank(Level(0), &2), None);
        assert_eq!(keys.unrank(Level(0), 0), Some(0));
        assert_eq!(keys.unrank(Level(0), 1), Some(1));
        assert_eq!(keys.unrank(Level(0), 2), None);
    }

    /// The parallel compiler reads the same function as the
    /// sequential one on every assignment, for a table that exercises
    /// every shard window (pins the shard base offset `1 << variable`
    /// against the `>>` mutant, which would fold every shard onto
    /// bit 0).
    #[test]
    fn the_parallel_compiler_reads_the_same_function() {
        let number_variables = 6u32;
        let table: Vec<bool> = (0..64usize).map(|index| index % 3 != 0).collect();
        let mut sequential = Arena::new(
            ControllerId(0),
            BddController::new(number_variables),
            Box::new(NoOperationObserver),
        );
        let sequential_root = compiler_bdd(&mut sequential, ANCHOR, number_variables, &table);
        let mut parallel = Arena::new(
            ControllerId(0),
            BddController::new(number_variables),
            Box::new(NoOperationObserver),
        );
        let parallel_root =
            compiler_bdd_parallel(&mut parallel, ANCHOR, number_variables, &table, 4);
        for assignment in 0..64u64 {
            assert_eq!(
                evaluate(&parallel, parallel_root, assignment).expect("the pool resolves"),
                table[assignment as usize],
                "assignment {assignment}"
            );
        }
        assert_eq!(
            count_nodes(&parallel, parallel_root).expect("the pool resolves"),
            count_nodes(&sequential, sequential_root).expect("the pool resolves"),
        );
    }

    use crate::observer::NoOperationObserver;
    use crate::transduction::ANCHOR;
    use lisage_algebra::interface::ControllerId;
    use lisage_algebra::interface::Level;

    /// One compiled pool over the classic controller.
    fn compiled(number_variables: u32) -> Arena<BddController> {
        Arena::new(
            ControllerId(0),
            BddController::new(number_variables),
            Box::new(NoOperationObserver),
        )
    }

    #[test]
    fn or_compiles_to_four_nodes() {
        let table = [false, true, true, true];
        let mut pool = compiled(2);
        let root = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            4,
            "x0, x1 and the two terminals"
        );
        assert_eq!(
            count_satisfying(&pool, root, 2).expect("the pool resolves its own nodes"),
            3
        );
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                evaluate(&pool, root, index as u64).expect("the pool resolves its own nodes"),
                *value,
                "index {index}"
            );
        }
    }

    #[test]
    fn xor_compiles_to_five_nodes() {
        let table = [false, true, true, false];
        let mut pool = compiled(2);
        let root = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            5,
            "x0, the two x1 nodes, the terminals"
        );
        assert_eq!(
            count_satisfying(&pool, root, 2).expect("the pool resolves its own nodes"),
            2
        );
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                evaluate(&pool, root, index as u64).expect("the pool resolves its own nodes"),
                *value,
                "index {index}"
            );
        }
    }

    #[test]
    fn tautology_collapses_to_the_true_terminal() {
        let table = [true, true, true, true];
        let mut pool = compiled(2);
        let root = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            1,
            "the constant function is one node"
        );
        assert!(matches!(pool.resolve(root), Ok(Form::Terminal(true))));
        assert_eq!(
            count_satisfying(&pool, root, 2).expect("the pool resolves its own nodes"),
            4
        );
    }

    #[test]
    fn contradiction_collapses_to_the_default_terminal() {
        let table = [false, false, false, false];
        let mut pool = compiled(2);
        let root = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        assert_eq!(root, pool.default_terminal());
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            1
        );
        assert_eq!(
            count_satisfying(&pool, root, 2).expect("the pool resolves its own nodes"),
            0
        );
    }

    #[test]
    fn recompilation_is_a_hash_consing_hit() {
        let table = [false, true, true, false];
        let mut pool = compiled(2);
        let first = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        let created = pool.node_count();
        let second = compiler_bdd(&mut pool, ANCHOR, 2, &table);
        assert_eq!(first, second, "the same table lands on the same nodes");
        assert_eq!(pool.node_count(), created, "nothing is interned twice");
    }

    #[test]
    fn an_arc_below_the_next_level_weighs_the_crossed_variables() {
        // f = x0 and x2 over three variables: the level-1 nodes are
        // unanimous and collapse, so the arc 1 of the root lands two
        // levels below - the crossed variable x1 stays free.
        let table = [false, false, false, false, false, true, false, true];
        let mut pool = compiled(3);
        let root = compiler_bdd(&mut pool, ANCHOR, 3, &table);
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            4,
            "the root, the x2 node, the terminals"
        );
        assert_eq!(
            count_satisfying(&pool, root, 3).expect("the pool resolves its own nodes"),
            2,
            "x0 and x2 true, x1 free"
        );
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                evaluate(&pool, root, index as u64).expect("the pool resolves its own nodes"),
                *value,
                "index {index}"
            );
        }
    }

    #[test]
    fn a_root_below_level_zero_weighs_the_leading_variables() {
        // f = x2 over three variables: the root itself collapses to
        // the level-2 node - the leading variables x0 and x1 stay
        // free and weigh their completions.
        let table = [false, false, false, false, true, true, true, true];
        let mut pool = compiled(3);
        let root = compiler_bdd(&mut pool, ANCHOR, 3, &table);
        assert!(matches!(
            pool.resolve(root),
            Ok(Form::Node {
                level: Level(2),
                ..
            })
        ));
        assert_eq!(
            count_nodes(&pool, root).expect("the pool resolves its own nodes"),
            3,
            "the x2 node and the terminals"
        );
        assert_eq!(
            count_satisfying(&pool, root, 3).expect("the pool resolves its own nodes"),
            4,
            "x2 true, x0 and x1 free"
        );
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                evaluate(&pool, root, index as u64).expect("the pool resolves its own nodes"),
                *value,
                "index {index}"
            );
        }
    }

    /// The smallest split case, with a table whose `table[1]` and
    /// `table[4]` differ: three variables, four threads (`split = 2`),
    /// so shard 0's `Level(2)` node reads `table[0]` and `table[4]` -
    /// the same window the sequential all-zero path reaches - and
    /// the parallel build is the sequential compiler's form on
    /// every assignment and in the node count. Pins the shard window
    /// `(offset = shard, stride = 1 << split)` against any shift of
    /// the stride or the offset.
    #[test]
    fn the_smallest_split_builds_the_sequential_form() {
        let table = [false, true, false, true, false, false, true, false];
        assert_ne!(table[1], table[4]);
        let mut sequential = compiled(3);
        let sequential_root = compiler_bdd(&mut sequential, ANCHOR, 3, &table);
        let mut parallel = compiled(3);
        let parallel_root = compiler_bdd_parallel(&mut parallel, ANCHOR, 3, &table, 4);
        for assignment in 0..8u64 {
            assert_eq!(
                evaluate(&parallel, parallel_root, assignment).expect("the pool resolves"),
                table[assignment as usize],
                "assignment {assignment}"
            );
        }
        assert_eq!(
            count_nodes(&parallel, parallel_root).expect("the pool resolves"),
            count_nodes(&sequential, sequential_root).expect("the pool resolves"),
        );
        assert_eq!(
            count_satisfying(&parallel, parallel_root, 3).expect("the pool resolves"),
            count_satisfying(&sequential, sequential_root, 3).expect("the pool resolves"),
        );
    }
}
