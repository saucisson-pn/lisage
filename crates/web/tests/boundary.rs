//! Boundary test (M1-2): lisage-web never depends on lisage-backend.
//!
//! Reads the real `cargo metadata` graph, walks the full dependency closure
//! (direct and transitive, via resolve nodes) from lisage-web, and fails if
//! lisage-backend is reachable.

use std::collections::{HashSet, VecDeque};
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

fn package_id(metadata: &Value, name: &str) -> String {
    metadata["packages"]
        .as_array()
        .expect("packages is an array")
        .iter()
        .find(|package| package["name"] == name)
        .unwrap_or_else(|| panic!("{name} is a workspace member"))
        .get("id")
        .expect("package has an id")
        .as_str()
        .expect("id is a string")
        .to_owned()
}

/// Every package reachable from `root_id` over the resolve graph, including
/// the root itself.
fn reachable_closure(metadata: &Value, root_id: &str) -> HashSet<String> {
    let nodes = metadata["resolve"]["nodes"]
        .as_array()
        .expect("resolve.nodes is an array");
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::from([root_id.to_owned()]);
    while let Some(current) = queue.pop_front() {
        if !seen.insert(current.clone()) {
            continue;
        }
        let deps = nodes
            .iter()
            .find(|node| node["id"] == current)
            .expect("every package has a resolve node")
            .get("deps")
            .expect("node has deps")
            .as_array()
            .expect("deps is an array");
        for dep in deps {
            queue.push_back(dep["pkg"].as_str().expect("dep pkg is a string").to_owned());
        }
    }
    seen
}

#[test]
fn web_never_depends_on_backend() {
    let metadata = cargo_metadata();
    let web_id = package_id(&metadata, "lisage-web");
    let backend_id = package_id(&metadata, "lisage-backend");
    let reachable = reachable_closure(&metadata, &web_id);
    assert!(
        !reachable.contains(&backend_id),
        "lisage-web must never depend on lisage-backend, directly or transitively (M1-2 boundary)"
    );
}
