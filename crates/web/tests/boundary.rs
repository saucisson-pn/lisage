//! Boundary test (M1-2): lisage-web never depends on lisage-backend.
//!
//! Reads the real `cargo metadata` graph and fails if any dependency edge
//! (direct or transitive, via resolve nodes) runs from lisage-web to
//! lisage-backend.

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

#[test]
fn web_never_depends_on_backend() {
    let metadata = cargo_metadata();
    let web_package_id = metadata["packages"]
        .as_array()
        .expect("packages is an array")
        .iter()
        .find(|package| package["name"] == "lisage-web")
        .expect("lisage-web is a workspace member")
        .get("id")
        .expect("package has an id")
        .as_str()
        .expect("id is a string")
        .to_owned();

    let backend_package_id = metadata["packages"]
        .as_array()
        .expect("packages is an array")
        .iter()
        .find(|package| package["name"] == "lisage-backend")
        .expect("lisage-backend is a workspace member")
        .get("id")
        .expect("package has an id")
        .as_str()
        .expect("id is a string")
        .to_owned();

    let reachable: Vec<&str> = metadata["resolve"]["nodes"]
        .as_array()
        .expect("resolve.nodes is an array")
        .iter()
        .find(|node| node["id"] == web_package_id)
        .expect("lisage-web has a resolve node")
        .get("deps")
        .expect("node has deps")
        .as_array()
        .expect("deps is an array")
        .iter()
        .map(|dep| dep["pkg"].as_str().expect("dep pkg is a string"))
        .collect();

    assert!(
        !reachable.contains(&backend_package_id.as_str()),
        "lisage-web must never depend on lisage-backend (M1-2 boundary); reachable: {reachable:?}"
    );
}
