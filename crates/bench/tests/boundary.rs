//! Boundary test (M2-2, issue #14): the workspace dependency graph and
//! the frozen signatures of the core contract.
//!
//! Two families:
//! - the graph: for each crate, the real `cargo metadata` dependency set
//!   (workspace members, normal kind) must equal the allowed set, in
//!   both directions;
//! - the signatures: the `Send`/`Sync` bounds and the contract shapes
//!   are pinned textually in the sources, so a widening cannot land
//!   silently.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::process::Command;

use serde_json::Value;

fn cargo_metadata() -> Value {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1"])
        .output()
        .expect("cargo metadata must run");
    assert!(output.status.success(), "cargo metadata failed");
    serde_json::from_slice(&output.stdout).expect("cargo metadata emits JSON")
}

fn package_by_name<'a>(metadata: &'a Value, name: &str) -> &'a Value {
    metadata["packages"]
        .as_array()
        .expect("packages is an array")
        .iter()
        .find(|package| package["name"] == name)
        .unwrap_or_else(|| panic!("{name} is a workspace member"))
}

fn member_names(metadata: &Value) -> HashSet<String> {
    metadata["workspace_members"]
        .as_array()
        .expect("workspace_members is an array")
        .iter()
        .map(|id| {
            metadata["packages"]
                .as_array()
                .expect("packages is an array")
                .iter()
                .find(|package| package["id"] == *id)
                .expect("every member is a package")
                .get("name")
                .and_then(Value::as_str)
                .expect("package names are strings")
                .to_owned()
        })
        .collect()
}

fn crate_source(crate_dir: &str, file: &str) -> String {
    let path = format!("/{}/../{crate_dir}/src/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|failure| panic!("the {crate_dir} source must be readable: {failure}"))
}

/// The allowed workspace graph: every crate, its allowed dependencies
/// (M2-2 boundary; the web boundary is the M1-2 rule: web never
/// depends on backend, asserted here transitively through its
/// allowed set).
fn allowed_graph() -> BTreeMap<&'static str, &'static [&'static str]> {
    BTreeMap::from([
        ("lisage-lang", &[] as &[&str]),
        ("lisage-algebra", &["lisage-lang"]),
        ("lisage-plan", &["lisage-lang"]),
        (
            "lisage-core",
            &["lisage-lang", "lisage-algebra", "lisage-plan"],
        ),
        ("lisage-reader", &["lisage-core"]),
        ("lisage-backend", &["lisage-core"]),
        (
            "lisage-bench",
            &["lisage-core", "lisage-lang", "lisage-plan"],
        ),
        ("lisage-web", &["lisage-core", "lisage-reader"]),
    ])
}

#[test]
fn the_workspace_graph_matches_the_allowed_boundaries() {
    let metadata = cargo_metadata();
    let members = member_names(&metadata);
    let allowed = allowed_graph();
    let allowed_keys: HashSet<&str> = allowed.keys().copied().collect();
    let members_ref: HashSet<&str> = members.iter().map(String::as_str).collect();
    assert_eq!(
        allowed_keys, members_ref,
        "every workspace crate is covered by the boundary map"
    );

    for (crate_name, allowed_deps) in &allowed {
        let package = package_by_name(&metadata, crate_name);
        let mut real: BTreeSet<&str> = BTreeSet::new();
        let dependencies = package["dependencies"].as_array();
        for dependency in dependencies.expect("dependencies is an array") {
            let kind = dependency["kind"].as_str().unwrap_or("normal");
            if kind != "normal" {
                continue;
            }
            let name = dependency["name"]
                .as_str()
                .expect("dependency name is a string");
            if members.contains(name) {
                real.insert(name);
            }
        }
        let expected: BTreeSet<&str> = allowed_deps.iter().copied().collect();
        assert_eq!(
            real, expected,
            "crate {crate_name}: workspace dependency set must equal the allowed boundary"
        );
    }
}

#[test]
fn the_contract_signatures_are_frozen() {
    let contract = crate_source("algebra", "interface.rs");
    for needle in [
        "pub trait CycleGroup: Send + Sync",
        "pub trait KeyAlgebra: Send + Sync",
        "pub trait Controller: Send + Sync",
        "pub trait Pool: Send + Sync",
        "pub struct Fingerprint(pub u64)",
        "pub enum FixingPolicy",
        "fn controller_id(&self) -> ControllerId",
        "fn class_bits(&self) -> u32",
        "fn fingerprint(&self) -> Fingerprint",
        "fn fixing_policy(&self) -> FixingPolicy",
        "pub struct InputArc<Argument>",
    ] {
        assert!(contract.contains(needle), "the contract must pin: {needle}");
    }

    let observer = crate_source("core", "observer.rs");
    assert!(
        observer.contains("pub trait Observer: Send + Sync"),
        "the observer port must keep its Send/Sync bound"
    );

    let error = crate_source("core", "error.rs");
    assert!(
        error.contains("pub enum CoreError"),
        "the boundary error must stay typed"
    );
}

#[test]
fn the_eight_workspace_crates_exist() {
    let root = format!("{}/..", env!("CARGO_MANIFEST_DIR"));
    for name in [
        "lang", "algebra", "plan", "core", "reader", "backend", "bench", "web",
    ] {
        let directory = std::path::Path::new(&root).join(name);
        assert!(directory.is_dir(), "crate directory {name} must exist");
    }
}
