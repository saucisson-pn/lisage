//! Ablation switches (iteration 4, issue #167): every named
//! configuration of bench/configs/registry.json must reproduce the flat
//! oracle exactly - a switch activates or deactivates an existing
//! reduction or cache, it never changes the semantics of the lane. The
//! tests spawn the confrontation binary with the REACH_* environment of
//! each config, so the switches are exercised end to end, through the
//! same code path as the bench runner.

use std::process::Command;

const N6: &str = "models/philosophers-n6.pnml";
const COLLAPSE_DEMO: &str = "models/collapse-demo.pnml";

/// Run the binary on `model` with the given env factors; returns
/// (exit ok, stdout measure line, optional v2 stats line on stderr).
fn run_config(
    model: &str,
    factors: &[(&str, &str)],
    stats: bool,
) -> (bool, serde_json::Value, Option<serde_json::Value>) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_confrontation"));
    command
        .args(["measure-charge", "pnml-reach", model])
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    for (key, value) in factors {
        command.env(key, value);
    }
    if stats {
        command.env("REACH_STATS", "1");
    }
    let output = command.output().expect("the confrontation binary runs");
    let stdout = String::from_utf8(output.stdout).expect("stdout is utf-8");
    let stderr = String::from_utf8(output.stderr).expect("stderr is utf-8");
    let measure = serde_json::from_str(
        stdout
            .lines()
            .find(|line| line.contains("\"tool\":\"lisage\""))
            .unwrap_or(&stdout),
    )
    .expect("the measure line is JSON");
    let v2 = stderr
        .lines()
        .find(|line| line.contains("\"schema\":\"v2\""))
        .and_then(|line| serde_json::from_str(line).ok());
    (output.status.success(), measure, v2)
}

#[test]
fn test_base_config_reproduces_the_oracle_and_echoes_the_config() {
    let (ok, measure, v2) = run_config(
        N6,
        &[
            ("REACH_ENGINE", "saturation-chained"),
            ("REACH_CONFIG_ID", "base"),
            ("REACH_CONFIGURATION", "{\"memo\":\"on\"}"),
        ],
        true,
    );
    assert!(ok, "the base config passes the oracle cross-check");
    assert_eq!(measure["satisfactions"], 416);
    assert_eq!(measure["config_id"], "base");
    assert_eq!(measure["representation"], "flat");
    let v2 = v2.expect("the stats run emits the v2 trace");
    assert_eq!(v2["config_id"], "base");
    assert_eq!(v2["configuration"]["memo"], "on");
}

#[test]
fn test_no_collapse_keeps_the_oracle_with_at_least_as_many_nodes() {
    let (ok_base, base, _) = run_config(N6, &[("REACH_ENGINE", "saturation-chained")], false);
    let (ok, off, _) = run_config(
        N6,
        &[
            ("REACH_ENGINE", "saturation-chained"),
            ("REACH_COLLAPSE", "off"),
        ],
        false,
    );
    assert!(ok_base && ok, "both configs pass the oracle");
    assert_eq!(off["satisfactions"], 416);
    let nodes_off = off["nodes"].as_u64().unwrap();
    let nodes_base = base["nodes"].as_u64().unwrap();
    assert!(
        nodes_off >= nodes_base,
        "collapse off keeps every node: {nodes_off} >= {nodes_base}"
    );
}

#[test]
fn test_default_on_keeps_the_oracle() {
    let (ok, measure, _) = run_config(
        N6,
        &[("REACH_ENGINE", "frontier"), ("REACH_DEFAULT", "on")],
        false,
    );
    assert!(ok, "default-on passes the oracle");
    assert_eq!(measure["satisfactions"], 416);
}

#[test]
fn test_no_memo_keeps_the_oracle_with_zero_hits() {
    let (ok, _measure, v2) = run_config(
        N6,
        &[
            ("REACH_ENGINE", "saturation-chained"),
            ("REACH_MEMO", "off"),
            ("REACH_CONFIG_ID", "no-memo"),
        ],
        true,
    );
    assert!(ok, "no-memo passes the oracle");
    let v2 = v2.expect("the stats run emits the v2 trace");
    assert_eq!(v2["config_id"], "no-memo");
    // With the memo off, no operation records a hit (null only where the
    // counter does not exist at all, e.g. memo_invalidate).
    for op in v2["ops"].as_array().expect("ops is an array") {
        if !op["hits"].is_null() {
            assert_eq!(op["hits"], 0, "no hit is recorded with memo off: {op}");
        }
    }
}

#[test]
fn test_collapse_demo_model_oracle() {
    let (ok, measure, _) = run_config(
        COLLAPSE_DEMO,
        &[("REACH_ENGINE", "saturation-chained")],
        false,
    );
    assert!(ok, "collapse-demo passes the oracle");
    assert_eq!(measure["satisfactions"], 2);
}

#[test]
fn test_tower_config_is_constant_and_bijective() {
    let (ok, measure, v2) = run_config(
        N6,
        &[
            ("REACH_REPRESENTATION", "tower"),
            ("REACH_CONFIG_ID", "tower"),
            ("REACH_CONFIGURATION", "{\"representation\":\"tower\"}"),
        ],
        true,
    );
    assert!(ok, "the tower passes the flat oracle");
    assert_eq!(measure["satisfactions"], 416);
    assert_eq!(measure["nodes"], 6);
    assert_eq!(measure["representation"], "hierarchical");
    let v2 = v2.expect("the stats run emits the v2 trace");
    assert!(v2.get("representation_detail").is_some(), "v2 trace: {v2}");
    assert_eq!(v2["config_id"], "tower");
}

#[test]
fn test_tower_is_immune_to_the_collapse_switch() {
    // Interaction collapse x representation: the tower controller pins
    // collapse off (hsdd.rs TowerController), so forcing the switch on
    // must not destroy the instantiation record - the known origin-spike
    // bug is controlled here.
    let (ok, measure, _) = run_config(
        N6,
        &[
            ("REACH_REPRESENTATION", "tower"),
            ("REACH_COLLAPSE", "on"),
            ("REACH_CONFIG_ID", "tower-collapse-on"),
        ],
        false,
    );
    assert!(ok, "tower + collapse forced on still passes the oracle");
    assert_eq!(measure["satisfactions"], 416);
    assert_eq!(measure["nodes"], 6);
}

#[test]
fn test_jacobi_and_chained_both_match_the_oracle() {
    for engine in ["saturation-jacobi", "saturation-chained"] {
        let (ok, measure, _) = run_config(N6, &[("REACH_ENGINE", engine)], false);
        assert!(ok, "{engine} passes the oracle");
        assert_eq!(measure["satisfactions"], 416, "{engine}");
    }
}
