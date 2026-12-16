//! The parallel lane of the measurement binary pinned equal to the
//! sequential compiler (M11-2, issue #161): the thread count is a
//! wall-clock budget, never a semantics - the counts and every read
//! of the compiled function are identical whatever the split.

use lisage_bench::confrontation::table_lcg;
use lisage_core::arena::Arena;
use lisage_core::bdd::{
    BddController, compiler_bdd, compiler_bdd_parallel, count_nodes, count_satisfying, evaluate,
};
use lisage_core::interface::ControllerId;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

/// A fresh pool over the classic BDD instance.
fn fresh(number_variables: u32) -> Arena<BddController> {
    Arena::new(
        ControllerId(0),
        BddController::new(number_variables),
        Box::new(NoOperationObserver),
    )
}

/// The parallel lane counts and reads exactly like the sequential
/// compiler: the shards merge into the measurement pool, the split
/// levels combine back, and the compiled function is the same
/// function on every assignment.
#[test]
fn test_the_parallel_lane_counts_like_the_sequential_compiler() {
    let number_variables = 10u32;
    let table = table_lcg(number_variables);
    let mut sequential = fresh(number_variables);
    let sequential_root = compiler_bdd(&mut sequential, ANCHOR, number_variables, &table);
    let mut parallel = fresh(number_variables);
    let parallel_root = compiler_bdd_parallel(&mut parallel, ANCHOR, number_variables, &table, 4);
    assert_eq!(
        count_nodes(&parallel, parallel_root),
        count_nodes(&sequential, sequential_root)
    );
    assert_eq!(
        count_satisfying(&parallel, parallel_root, number_variables)
            .expect("the pool resolves its own nodes"),
        count_satisfying(&sequential, sequential_root, number_variables)
            .expect("the pool resolves its own nodes")
    );
    for (index, value) in table.iter().enumerate() {
        assert_eq!(
            evaluate(&parallel, parallel_root, index as u64)
                .expect("the pool resolves its own nodes"),
            *value,
            "index {index}"
        );
    }
}

/// The thread budget never changes the result: one thread is the
/// sequential compiler, a non-power-of-two budget splits to the
/// power of two below it, and a budget deeper than the table falls
/// back - every path counts exactly like the reference.
#[test]
fn test_the_thread_budget_never_changes_the_result() {
    let number_variables = 6u32;
    let table = table_lcg(number_variables);
    let mut reference = fresh(number_variables);
    let reference_root = compiler_bdd(&mut reference, ANCHOR, number_variables, &table);
    for threads in [1usize, 2, 3, 5, 8, 1024] {
        let mut pool = fresh(number_variables);
        let root = compiler_bdd_parallel(&mut pool, ANCHOR, number_variables, &table, threads);
        assert_eq!(
            count_nodes(&pool, root),
            count_nodes(&reference, reference_root),
            "threads {threads}"
        );
        assert_eq!(
            count_satisfying(&pool, root, number_variables)
                .expect("the pool resolves its own nodes"),
            count_satisfying(&reference, reference_root, number_variables)
                .expect("the pool resolves its own nodes"),
            "threads {threads}"
        );
    }
}
