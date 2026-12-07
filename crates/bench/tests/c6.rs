//! Statement C6 (M2-4, issue #16): identical reproduction - the
//! pool reproduces the witness libraries node for node on the
//! classic BDD instance, and the sentential instance installs without
//! ad hoc extension. Green since M2-16 (issue #28): the classic BDD
//! instance of the pool (crates/core/src/bdd.rs) compiles the same
//! truth tables the containerized witnesses receive (M2-15, issue
//! #27, ADR-0107), and the differential here runs it against the
//! internal mini-BDD witness on the real charges and the
//! deterministic LCG charges; the sentential installation through the
//! vtree (crates/bench/src/sdd.rs) installs the tower without
//! extending the kernel. The containerized external witnesses replay
//! the same counts outside CI (local only, ADR-0107).

use std::collections::BTreeSet;

use lisage_algebra::vtree::Vtree;
use lisage_bench::confrontation::{load_cnf, load_pnml, table_lcg};
use lisage_bench::sdd::{installer_sdd, pool_for_sdd};
use lisage_bench::witness_bdd::MiniBdd;
use lisage_core::arena::Arena;
use lisage_core::bdd::{BddController, compiler_bdd, count_nodes, count_satisfying};
use lisage_core::interface::ControllerId;
use lisage_core::observer::NoOpObserver;
use lisage_core::transduction::ANCHOR;

/// Nodes of the BDD of the real SATLIB load uf20-01.cnf (pinned at
/// M2-15 through the mini-BDD witness, issue #27).
const CNF_UF20_01_NODES: u64 = 51;
/// Satisfactions of uf20-01.cnf.
const CNF_UF20_01_SATISFACTIONS: u64 = 8;
/// Nodes of the transition relation of the MCC model
/// SwimmingPool-1.pnml (pinned at M2-15).
const PNML_SWIMMINGPOOL_NODES: u64 = 1859;
/// Firing pairs of SwimmingPool-1.pnml.
const PNML_SWIMMINGPOOL_SATISFACTIONS: u64 = 1408;
/// Nodes of the transition relation of the MCC model
/// erk-000001.pnml (heavy, pinned at M2-15).
const PNML_ERK_NODES: u64 = 9721;
/// Firing pairs of erk-000001.pnml.
const PNML_ERK_SATISFACTIONS: u64 = 8672;

/// Compiles one table into the pool's classic BDD instance and
/// returns the cross-check pair (nodes, satisfactions).
fn pool_counts(number_variables: u32, table: &[bool]) -> (u64, u64) {
    let mut pool = Arena::new(
        ControllerId(0),
        BddController::new(number_variables),
        Box::new(NoOpObserver),
    );
    let root = compiler_bdd(&mut pool, ANCHOR, number_variables, table);
    let nodes = count_nodes(&pool, root);
    let satisfactions = count_satisfying(&pool, root, number_variables)
        .expect("the pool resolves its own nodes");
    (nodes, satisfactions)
}

/// The mini-BDD witness on the same table: (nodes, satisfactions) -
/// the satisfactions counted from the table itself, the ground
/// truth the pool's fold must reproduce.
fn witness_counts(number_variables: u32, table: &[bool]) -> (u64, u64) {
    let mut witness = MiniBdd::new();
    let root = witness.build_table(number_variables, table);
    let nodes = witness.count_nodes(root);
    let satisfactions = table.iter().filter(|value| **value).count() as u64;
    (nodes, satisfactions)
}

/// C6, differential half: the pool's classic BDD instance reproduces
/// the mini-BDD witness node for node and satisfaction for
/// satisfaction on the real charges, at the pinned constants of the
/// confrontation (issue #27).
#[test]
fn test_c6_the_pool_reproduces_the_witness_on_the_real_charges() {
    let charges = [
        (
            "models/uf20-01.cnf",
            CNF_UF20_01_NODES,
            CNF_UF20_01_SATISFACTIONS,
        ),
        (
            "models/SwimmingPool-1.pnml",
            PNML_SWIMMINGPOOL_NODES,
            PNML_SWIMMINGPOOL_SATISFACTIONS,
        ),
    ];
    for (path, pinned_nodes, pinned_satisfactions) in charges {
        let (number_variables, table) = load_cnf(path)
            .or_else(|_| load_pnml(path))
            .unwrap_or_else(|_| panic!("charge {path} loaded"));
        let pool = pool_counts(number_variables, &table);
        let witness = witness_counts(number_variables, &table);
        assert_eq!(pool, witness, "the pool reproduces the witness on {path}");
        assert_eq!(pool.0, pinned_nodes, "nodes pinned on {path}");
        assert_eq!(pool.1, pinned_satisfactions, "satisfactions pinned on {path}");
    }
}

/// C6, differential half: the same reproduction on the deterministic
/// LCG charges (the differential itself is the check - both engines
/// build the same table, the counts must agree).
#[test]
fn test_c6_the_pool_reproduces_the_witness_on_the_lcg_charges() {
    for number_variables in [4u32, 12] {
        let table = table_lcg(number_variables);
        let pool = pool_counts(number_variables, &table);
        let witness = witness_counts(number_variables, &table);
        assert_eq!(
            pool,
            witness,
            "the pool reproduces the witness on alea-lcg {number_variables}"
        );
    }
}

/// C6, differential half: the heavy MCC load erk-000001.pnml (22
/// variables, 2^22-entry truth table), ignored by default - run
/// explicitly with cargo nextest run -p lisage-bench -- --ignored.
#[test]
#[ignore = "heavy: 2^22-entry truth table"]
fn test_c6_the_pool_reproduces_the_witness_on_the_heavy_charge() {
    let (number_variables, table) =
        load_pnml("models/erk-000001.pnml").expect("the heavy charge loads");
    let pool = pool_counts(number_variables, &table);
    let witness = witness_counts(number_variables, &table);
    assert_eq!(pool, witness, "the pool reproduces the witness on erk-000001");
    assert_eq!(pool.0, PNML_ERK_NODES);
    assert_eq!(pool.1, PNML_ERK_SATISFACTIONS);
}

/// C6, sentential half: the sentential instance installs through the
/// vtree without any ad hoc extension of the kernel - the tower of
/// local anchors over the pool, the root level counting the corpus.
#[test]
fn test_c6_the_sentential_instance_installs_without_ad_hoc_extension() {
    let vtree = Vtree::node(
        Vtree::node(Vtree::leaf(0), Vtree::leaf(1)),
        Vtree::node(Vtree::leaf(2), Vtree::leaf(3)),
    );
    let corpus: BTreeSet<Vec<u64>> = [
        vec![0, 1, 0, 0],
        vec![0, 1, 1, 0],
        vec![0, 2, 0, 1],
        vec![1, 0, 0, 2],
        vec![1, 0, 1, 2],
        vec![2, 1, 0, 0],
    ]
    .into_iter()
    .collect();
    let mut pool = pool_for_sdd(&vtree, &corpus).expect("the corpus installs");
    let levels = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
    assert_eq!(
        levels[0].cardinality,
        corpus.len() as u64,
        "the root level counts the whole corpus"
    );
}
