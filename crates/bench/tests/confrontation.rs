//! Tests of the witness-harness charges (M2-15, issue #27,
//! ADR-0107): the pinned cross-check constants of the real charges
//! and of the deterministic LCG charge, the standard stdin
//! serialization, the PNML reader, and the typed errors. The
//! constants are enforced through the internal mini-BDD witness
//! (lisage_bench::witness_bdd), independent of the kernel by
//! construction; the kernel-side differential lands with the classic
//! BDD instance (M2-16, issue #28).

use lisage_bench::confrontation::{
    Charge, ChargeError, LCG_INCREMENT, LCG_MULTIPLIER, SEED_LCG, load_cnf, load_pnml,
    load_pnml_network, reachable_count, serialize_charge, serialize_charge_stdin, table_cnf,
    table_lcg, table_relation,
};
use lisage_bench::pnml::{NetworkPetri, PnmlDocument, PnmlError};
use lisage_bench::witness_bdd::MiniBdd;
use lisage_bench::xml::parse_xml;

/// Satisfactions of the LCG table for n = 4 (pinned, deterministic).
const SATISFACTIONS_LCG_N4: u64 = 7;
/// Satisfactions of the LCG table for n = 12 (pinned, deterministic).
const SATISFACTIONS_LCG_N12: u64 = 2074;
/// Nodes of the BDD of the real SATLIB load uf20-01.cnf (20
/// variables, 91 clauses, phase-transition 3-SAT): pinned, and
/// cross-checked against the OxiDD witness in the original
/// repository on the same stdin table.
const CNF_UF20_01_NODES: u64 = 51;
/// Satisfactions of uf20-01.cnf.
const CNF_UF20_01_SATISFACTIONS: u64 = 8;
/// Nodes of the transition relation of the MCC model
/// SwimmingPool-PT-01 (9 places, 7 transitions, 18 variables).
const PNML_SWIMMINGPOOL_NODES: u64 = 1859;
/// Firing pairs of SwimmingPool-PT-01.
const PNML_SWIMMINGPOOL_SATISFACTIONS: u64 = 1408;
/// Nodes of the transition relation of the MCC model ERK-PT-000001
/// (11 places, 11 transitions, 22 variables, heavy).
const PNML_ERK_NODES: u64 = 9721;
/// Firing pairs of ERK-PT-000001.
const PNML_ERK_SATISFACTIONS: u64 = 8672;

/// Number of true entries of a truth table: the cross-check value
/// every witness computes from the same stdin serialization.
fn satisfactions(table: &[bool]) -> u64 {
    table.iter().filter(|value| **value).count() as u64
}

/// One draw of the charge LCG (high bit of the state).
fn next_bit(state: &mut u64) -> bool {
    *state = state
        .wrapping_mul(LCG_MULTIPLIER)
        .wrapping_add(LCG_INCREMENT);
    (*state >> 63) == 1
}

/// Temporary-file counter: a unique name per call (under cargo test,
/// the tests of one binary run as threads of a single process).
static COUNTER_FILES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Writes content to a unique temporary file and returns its path.
fn write_temporary(name: &str, content: &str) -> std::path::PathBuf {
    let index = COUNTER_FILES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "confrontation-test-{name}-{}-{index}.txt",
        std::process::id()
    ));
    std::fs::write(&path, content).expect("temporary file written");
    path
}

/// The alea-lcg charge: pinned satisfactions (deterministic LCG), and
/// the mini-BDD witness evaluates the exact table it is built from,
/// entry by entry.
#[test]
fn test_alea_lcg_satisfactions_pinned() {
    for (number_variables, expected) in
        [(4u32, SATISFACTIONS_LCG_N4), (12u32, SATISFACTIONS_LCG_N12)]
    {
        let table = table_lcg(number_variables);
        assert_eq!(satisfactions(&table), expected, "n={number_variables}");
        let mut witness = MiniBdd::new();
        let root = witness.build_table(number_variables, &table);
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                witness.evaluate(root, index as u64),
                *value,
                "n={number_variables}, index={index}"
            );
        }
    }
}

/// The alea-lcg charge: the variable guard (zero, beyond the maximum,
/// unreadable) is a typed error, never a panic.
#[test]
fn test_alea_lcg_guard_refused() {
    for argument in ["0", "25", "abc"] {
        let error = serialize_charge(&Charge::AleaLcg, argument).expect_err("guard rejected");
        assert!(
            matches!(error, ChargeError::GuardViolated { .. }),
            "argument {argument}: typed error GuardViolated"
        );
    }
}

/// The cnf charge on the real SATLIB load uf20-01.cnf: pinned node
/// count and pinned satisfactions through the mini-BDD witness, the
/// cross-check pair every containerized witness must reproduce.
#[test]
fn test_cnf_uf20_pinned() {
    let (number_variables, table) = load_cnf("models/uf20-01.cnf").expect("cnf charge loaded");
    assert_eq!(number_variables, 20);
    assert_eq!(satisfactions(&table), CNF_UF20_01_SATISFACTIONS);
    let mut witness = MiniBdd::new();
    let root = witness.build_table(number_variables, &table);
    assert_eq!(
        witness.count_nodes(root),
        CNF_UF20_01_NODES,
        "uf20-01 nodes"
    );
}

/// The pnml charge on the real MCC load SwimmingPool-1.pnml: pinned
/// node count of the transition relation (18 variables) and pinned
/// number of firing pairs.
#[test]
fn test_pnml_swimmingpool_pinned() {
    let (number_variables, table) =
        load_pnml("models/SwimmingPool-1.pnml").expect("pnml charge loaded");
    assert_eq!(number_variables, 18);
    assert_eq!(satisfactions(&table), PNML_SWIMMINGPOOL_SATISFACTIONS);
    let mut witness = MiniBdd::new();
    let root = witness.build_table(number_variables, &table);
    assert_eq!(
        witness.count_nodes(root),
        PNML_SWIMMINGPOOL_NODES,
        "SwimmingPool-1 nodes"
    );
}

/// The problem-level reference (M11-8, issue #167): the reachable-state
/// counts of the two corpus models, computed by explicit bounded
/// enumeration and pinned here before any measurement trusts them.
#[test]
fn test_pnml_reach_reference_pinned() {
    let swimmingpool =
        load_pnml_network("models/SwimmingPool-1.pnml").expect("SwimmingPool-1 parsed");
    assert_eq!(
        reachable_count(&swimmingpool).expect("reachable count"),
        89621,
        "SwimmingPool-1 reachable markings"
    );
    let erk = load_pnml_network("models/erk-000001.pnml").expect("erk-000001 parsed");
    assert_eq!(
        reachable_count(&erk).expect("reachable count"),
        13,
        "erk-000001 reachable markings"
    );
    let philosophers_n6 =
        load_pnml_network("models/philosophers-n6.pnml").expect("philosophers-n6 parsed");
    assert_eq!(
        reachable_count(&philosophers_n6).expect("reachable count"),
        416,
        "philosophers-n6 reachable markings (golden |R_6|)"
    );
    let philosophers_n8 =
        load_pnml_network("models/philosophers-n8.pnml").expect("philosophers-n8 parsed");
    assert_eq!(
        reachable_count(&philosophers_n8).expect("reachable count"),
        3104,
        "philosophers-n8 reachable markings (golden |R_8|)"
    );
    let philosophers_n10 =
        load_pnml_network("models/philosophers-n10.pnml").expect("philosophers-n10 parsed");
    assert_eq!(
        reachable_count(&philosophers_n10).expect("reachable count"),
        23168,
        "philosophers-n10 reachable markings (golden |R_10|)"
    );
    let philosophers_n12 =
        load_pnml_network("models/philosophers-n12.pnml").expect("philosophers-n12 parsed");
    assert_eq!(
        reachable_count(&philosophers_n12).expect("reachable count"),
        172928,
        "philosophers-n12 reachable markings (golden |R_12|)"
    );
}

/// The symbolic reach engines of the pnml-reach lane (frontier fixpoint,
/// merged per-round image, merged relation) pinned against the oracle on
/// erk-000001: every engine must reproduce the same 13 markings.
#[test]
fn test_pnml_reach_symbolic_engines_pinned() {
    use lisage_bench::reach_symbolic::{
        reachable_symbolic, reachable_symbolic_merged, reachable_symbolic_relprod,
    };
    let erk = load_pnml_network("models/erk-000001.pnml").expect("erk-000001 parsed");
    let oracle = reachable_count(&erk).expect("reachable count");
    let (_, states) = reachable_symbolic(&erk).expect("frontier engine");
    assert_eq!(states, oracle, "frontier engine vs oracle");
    assert_eq!(states, 13, "erk-000001 golden |R|");
    let (_, states) = reachable_symbolic_merged(&erk).expect("merged engine");
    assert_eq!(states, 13, "merged engine golden |R|");
    let (_, states) = reachable_symbolic_relprod(&erk).expect("relprod engine");
    assert_eq!(states, 13, "relprod engine golden |R|");
    // the relprod engine over 2p interleaved levels on a bigger model, so a
    // level-count mutant cannot survive
    let philosophers_n6 =
        load_pnml_network("models/philosophers-n6.pnml").expect("philosophers-n6 parsed");
    let (_, states) = reachable_symbolic_relprod(&philosophers_n6).expect("relprod engine n6");
    assert_eq!(states, 416, "relprod engine golden |R_6|");
    // the protocol-line time conversion is pinned (a * -> / mutant changes it)
    use lisage_bench::confrontation::milliseconds;
    use std::time::Duration;
    assert_eq!(milliseconds(Duration::from_millis(1500)), 1500.0);
}

/// The pnml charge on the heavy MCC load erk-000001.pnml (22
/// variables, 2^22-entry truth table): pinned values, ignored by
/// default - run explicitly with cargo nextest run -p lisage-bench
/// -- --ignored.
#[test]
#[ignore = "heavy: 2^22-entry truth table"]
fn test_pnml_erk_pinned() {
    let (number_variables, table) =
        load_pnml("models/erk-000001.pnml").expect("pnml charge loaded");
    assert_eq!(number_variables, 22);
    assert_eq!(satisfactions(&table), PNML_ERK_SATISFACTIONS);
    let mut witness = MiniBdd::new();
    let root = witness.build_table(number_variables, &table);
    assert_eq!(
        witness.count_nodes(root),
        PNML_ERK_NODES,
        "erk-000001 nodes"
    );
}

/// The standard stdin serialization, pinned: first line n, then the
/// values 0/1, 64 per line (n = 7 wraps after the 64th value).
#[test]
fn test_serialize_charge_stdin_pinned() {
    let table = [false, true, true, false, false, false, true, true];
    assert_eq!(serialize_charge_stdin(3, &table), "3\n0 1 1 0 0 0 1 1\n");
    let large = vec![true; 128];
    let serialized = serialize_charge_stdin(7, &large);
    let lines: Vec<&str> = serialized.lines().collect();
    assert_eq!(lines[0], "7");
    assert_eq!(lines[1].split(' ').count(), 64);
    assert_eq!(lines[2].split(' ').count(), 64);
}

/// The cnf charge: malformed DIMACS inputs (missing problem line,
/// malformed problem line, unreadable literal, unterminated clause,
/// literal beyond n), a too large variable count, and an unreadable
/// file are typed errors, never swallowed.
#[test]
fn test_cnf_inputs_invalid() {
    let cases = [
        "1 2 0\n",
        "p sat 2 1\n1 0\n",
        "p cnf 2 1\nx 0\n",
        "p cnf 2 1\n1 2\n",
        "p cnf 2 1\n3 0\n",
    ];
    for (number, content) in cases.iter().enumerate() {
        let path = write_temporary(&format!("cnf-invalid-{number}"), content);
        let error = load_cnf(&path.display().to_string());
        assert!(
            matches!(error, Err(ChargeError::InvalidInput { .. })),
            "invalid input rejected: {content:?}"
        );
    }
    let path = write_temporary("cnf-guard", "p cnf 25 1\n1 0\n");
    let error = load_cnf(&path.display().to_string()).expect_err("guard rejected");
    assert!(matches!(error, ChargeError::GuardViolated { .. }));
    let error = load_cnf("models/does-not-exist.cnf").expect_err("missing file rejected");
    assert!(matches!(error, ChargeError::Wrapped { .. }));
}

/// The PNML reader of the charges: malformed documents (missing
/// attribute, invalid marking, unknown arc end, misoriented arc,
/// unsupported weight, malformed XML, wrong root element) are typed
/// errors, never swallowed.
#[test]
fn test_pnml_errors_typed() {
    let network = |content: &str| NetworkPetri::from_pnml(&PnmlDocument(content.to_string()));
    assert!(matches!(
        network(r#"<pnml><net id="t"><place/></net></pnml>"#).unwrap_err(),
        PnmlError::AttributeMissing { .. }
    ));
    assert!(matches!(
        network(
            r#"<pnml><net id="t"><place id="p0"><initialMarking><text>x</text></initialMarking></place></net></pnml>"#
        )
        .unwrap_err(),
        PnmlError::NumberInvalid { .. }
    ));
    assert!(matches!(
        network(
            r#"<pnml><net id="t"><place id="p0"/><transition id="t0"/><arc source="px" target="t0"/></net></pnml>"#
        )
        .unwrap_err(),
        PnmlError::ArcToUnknown { .. }
    ));
    assert!(matches!(
        network(
            r#"<pnml><net id="t"><place id="p0"/><place id="p1"/><arc source="p0" target="p1"/></net></pnml>"#
        )
        .unwrap_err(),
        PnmlError::MisorientedArc { .. }
    ));
    assert!(matches!(
        network(
            r#"<pnml><net id="t"><place id="p0"/><transition id="t0"/><arc source="p0" target="t0" weight="2"/></net></pnml>"#
        )
        .unwrap_err(),
        PnmlError::WeightUnsupported { .. }
    ));
    assert!(matches!(
        network(r#"<pnml><net id="t">"#).unwrap_err(),
        PnmlError::XmlMalformed { .. }
    ));
    assert!(matches!(
        network(r#"<foo/>"#).unwrap_err(),
        PnmlError::ElementUnexpected { .. }
    ));
}

/// The shared guards of the binary edge, pinned against mutants:
/// `check_variable_count` accepts 1..=MAX and refuses 0 and MAX+1; the
/// oracle cross-check accepts equal counts and refuses a divergence.
#[test]
fn test_shared_guards_pinned_against_mutants() {
    use lisage_bench::charges::check_variable_count;
    use lisage_bench::confrontation::{MAXIMUM_TRUTH_TABLE_VARIABLES, cross_check_symbolic_oracle};
    let charge = Charge::AleaLcg;
    assert_eq!(check_variable_count(&charge, 1).expect("n=1 accepted"), 1);
    assert_eq!(
        check_variable_count(&charge, MAXIMUM_TRUTH_TABLE_VARIABLES).expect("n=MAX accepted"),
        MAXIMUM_TRUTH_TABLE_VARIABLES
    );
    assert!(matches!(
        check_variable_count(&charge, 0).unwrap_err(),
        ChargeError::GuardViolated { .. }
    ));
    assert!(matches!(
        check_variable_count(&charge, MAXIMUM_TRUTH_TABLE_VARIABLES + 1).unwrap_err(),
        ChargeError::GuardViolated { .. }
    ));
    assert!(cross_check_symbolic_oracle(&Charge::PnmlReach, 13, 13).is_ok());
    assert!(matches!(
        cross_check_symbolic_oracle(&Charge::PnmlReach, 13, 14).unwrap_err(),
        ChargeError::GuardViolated { .. }
    ));
    // lane_threads_from: a positive integer wins, 0 / garbage / missing
    // fall back to the disclosed default budget.
    use lisage_bench::confrontation::lane_threads_from;
    assert_eq!(lane_threads_from(Some("4".to_string()), 2), 4);
    assert_eq!(lane_threads_from(Some("0".to_string()), 2), 2);
    assert_eq!(lane_threads_from(Some("x".to_string()), 2), 2);
    assert_eq!(lane_threads_from(None, 2), 2);
    // the wrapped variant preserves its cause (Error::source)
    use std::error::Error;
    let cause = std::io::Error::other("boom");
    let error = ChargeError::Wrapped {
        detail: "wrap".to_string(),
        source: Box::new(cause),
    };
    assert!(error.source().is_some());
    assert!(
        ChargeError::GuardViolated {
            charge: "x",
            detail: "y".to_string()
        }
        .source()
        .is_none()
    );
}

/// The pnml charge: a 13-place net exceeds the 2p <= 24 guard (a typed
/// error, no panic), the empty net is invalid input, the place index
/// resolves, and the charge names parse at the binary edge.
#[test]
fn test_pnml_bound_refused_and_names() {
    assert_eq!(Charge::from_name("cnf"), Some(Charge::Cnf));
    assert_eq!(Charge::from_name("pnml"), Some(Charge::Pnml));
    assert_eq!(Charge::from_name("alea-lcg"), Some(Charge::AleaLcg));
    assert_eq!(Charge::from_name("inexistante"), None);
    // protocol labels pinned (a label -> "" mutant changes the JSON line)
    assert_eq!(Charge::AleaLcg.label(), "alea-lcg");
    assert_eq!(Charge::Cnf.label(), "cnf");
    assert_eq!(Charge::Pnml.label(), "pnml");
    assert_eq!(Charge::PnmlReach.label(), "pnml-reach");
    let mut content = String::from(r#"<?xml version="1.0"?><pnml><net id="t"><page id="page">"#);
    for index in 0..13 {
        content.push_str(&format!(r#"<place id="p{index}"/>"#));
    }
    content.push_str(r#"<transition id="t0"/><arc source="p0" target="t0"/>"#);
    content.push_str(r#"<arc source="t0" target="p1"/></page></net></pnml>"#);
    let network = NetworkPetri::from_pnml(&PnmlDocument(content)).expect("13-place net parsed");
    assert_eq!(network.place_count(), 13);
    assert_eq!(network.transition_count(), 1);
    assert!(
        network
            .place_index(&lisage_bench::pnml::PlaceId("p0".to_string()))
            .is_some()
    );
    let error = table_relation(&network).expect_err("guard rejected");
    assert!(matches!(error, ChargeError::GuardViolated { .. }));
    let empty = NetworkPetri::from_pnml(&PnmlDocument(r#"<pnml><net id="t"/></pnml>"#.to_string()))
        .expect("empty net parsed");
    let error = table_relation(&empty).expect_err("empty net rejected");
    assert!(matches!(error, ChargeError::InvalidInput { .. }));
    let error = load_pnml("models/does-not-exist.pnml").expect_err("missing file rejected");
    assert!(matches!(error, ChargeError::Wrapped { .. }));
}

/// The name annotation is optional: a named place reads `Some`, a
/// nameless place reads `None` (pins `optional_name` against the
/// always-`Some(String::new())` mutant).
#[test]
fn test_pnml_the_name_annotation_is_optional() {
    let document = PnmlDocument(
        r#"<?xml version="1.0"?><pnml><net id="t"><page id="page"><place id="p0"><name><text>named</text></name></place><place id="p1"/><transition id="t0"/><arc source="p0" target="t0"/><arc source="t0" target="p1"/></page></net></pnml>"#
            .to_string(),
    );
    let network = NetworkPetri::from_pnml(&document).expect("net parsed");
    assert_eq!(network.places[0].name.as_deref(), Some("named"));
    assert_eq!(network.places[1].name, None);
}

/// The name text must sit in a `text` sub-element: a `name` wrapping an
/// unexpected element reads `None` (pins the `name == ELEMENT_TEXT`
/// guard in `text_direct_or_in_text` against the always-true mutant).
#[test]
fn test_pnml_name_with_unexpected_sub_element_reads_none() {
    let document = PnmlDocument(
        r#"<?xml version="1.0"?><pnml><net id="t"><page id="page"><place id="p0"><name><unexpected>hello</unexpected></name></place></page></net></pnml>"#
            .to_string(),
    );
    let network = NetworkPetri::from_pnml(&document).expect("net parsed");
    assert_eq!(network.places[0].name, None);
}

/// The `measure-charge` subcommand is dispatched to its own handler:
/// a small LCG charge measures successfully (exit code 0, one JSON
/// line on stdout). Pins the `Some("measure-charge")` match arm of
/// `main` against the delete-arm mutant (which would fall through to
/// the usage error) and the `number_variables == 0` guard of
/// `charge_table` against the `!=` mutant (which would refuse every
/// valid count).
#[test]
fn test_the_binary_measures_an_lcg_charge() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_confrontation"))
        .args(["measure-charge", "alea-lcg", "4"])
        .output()
        .expect("the confrontation binary runs");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).expect("stdout is utf-8");
    assert!(
        stdout.contains("\"tool\":\"lisage\""),
        "the lisage lane reports itself: {stdout}"
    );
    assert!(
        stdout.contains("\"nodes\":"),
        "the measurement line carries the node count: {stdout}"
    );
}

/// The binary's exit status is observable: no arguments is a usage
/// error (exit code 2), pinning `main -> ExitCode` against the
/// `Default::default()` mutant, which would always exit 0.
#[test]
fn test_the_binary_usage_error_exits_with_code_two() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_confrontation"))
        .output()
        .expect("the confrontation binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.stderr.is_empty(), "the usage line is written");
}

/// The literal sign drives the table: a positive literal is satisfied
/// by the bit set, a negative one by the bit clear (pins the
/// `literal > 0` branch of `table_cnf` against the `<` mutant).
#[test]
fn test_table_cnf_the_literal_sign() {
    assert_eq!(table_cnf(1, &[vec![1]]), vec![false, true]);
    assert_eq!(table_cnf(1, &[vec![-1]]), vec![true, false]);
    // Clause [1, -2]: satisfied unless x0 = 0 and x1 = 1 (index 2).
    assert_eq!(table_cnf(2, &[vec![1, -2]]), vec![true, true, false, true]);
}

/// A closing tag needs `>` right after the name: `<a></a x>` fails with
/// the exact `'>' expected` diagnostic (pins the `found == expected`
/// guard of `expect_char` against the always-true mutant, which would
/// misreport the failure as trailing content).
#[test]
fn test_xml_closing_tag_requires_the_greater_than() {
    let error = parse_xml("<a></a x>").expect_err("malformed closing tag rejected");
    assert_eq!(error.detail, "'>' expected");
    assert!(parse_xml("<a></a>").is_ok());
}

/// Property (ADR-0012 property tier): on deterministic pseudo-random
/// CNF charges, the truth table's satisfaction count equals an
/// independent brute-force count computed in the test, and the
/// mini-BDD witness evaluates the table it is built from on every
/// assignment (the charge LCG drives the generation).
#[test]
fn test_cnf_satisfactions_against_brute_force() {
    let mut state = SEED_LCG;
    for trial in 0..8u32 {
        let number_variables = 3 + trial % 4;
        let count_clauses = 2 + trial as usize * 3;
        let mut clauses: Vec<Vec<i64>> = Vec::new();
        for _ in 0..count_clauses {
            let mut clause: Vec<i64> = Vec::new();
            for _ in 0..3 {
                let pick = u64::from(next_bit(&mut state)) * 2 + u64::from(next_bit(&mut state));
                let variable = 1 + pick % u64::from(number_variables);
                let literal = if next_bit(&mut state) {
                    variable as i64
                } else {
                    -(variable as i64)
                };
                clause.push(literal);
            }
            clauses.push(clause);
        }
        let table = table_cnf(number_variables, &clauses);
        let expected = (0..(1u64 << number_variables))
            .filter(|index| {
                clauses.iter().all(|clause| {
                    clause.iter().any(|&literal| {
                        let bit = (index >> (literal.unsigned_abs() - 1)) & 1 == 1;
                        if literal > 0 { bit } else { !bit }
                    })
                })
            })
            .count() as u64;
        assert_eq!(satisfactions(&table), expected, "trial {trial}");
        let mut witness = MiniBdd::new();
        let root = witness.build_table(number_variables, &table);
        for (index, value) in table.iter().enumerate() {
            assert_eq!(
                witness.evaluate(root, index as u64),
                *value,
                "trial {trial}"
            );
        }
    }
}

/// The serialized charges (the orchestrator feed): the standard stdin
/// protocol starts with n and carries exactly 2^n values, ASCII
/// digits and layout only.
#[test]
fn test_serialize_charge_pinned() {
    for (charge, argument, number_variables) in [
        (Charge::Cnf, "models/uf20-01.cnf", 20u32),
        (Charge::Pnml, "models/SwimmingPool-1.pnml", 18),
    ] {
        let serialized = serialize_charge(&charge, argument).expect("charge serialized");
        let mut lines = serialized.lines();
        assert_eq!(lines.next(), Some(number_variables.to_string().as_str()));
        let values: usize = lines
            .flat_map(|line| line.split(' '))
            .filter(|token| !token.is_empty())
            .count();
        assert_eq!(values, 1usize << number_variables, "{argument}: 2^n values");
        assert!(
            serialized
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b' ' || byte == b'\n')
        );
    }
}
