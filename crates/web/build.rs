//! Build script (M1-8): the front assets are embedded into the binary.
//!
//! The real assets come from `web/dist` (built by `npm run build --prefix
//! web`, and built by the Dockerfile before the cargo stage). When the
//! directory is missing - a plain `cargo build` on a fresh checkout - a
//! placeholder page is written so the crate always compiles and the shell
//! test still sees the brand.

use std::env;
use std::fs;
use std::path::PathBuf;

const PLACEHOLDER: &str = "<!doctype html><html lang=\"en\"><head><title>Lisage</title></head>\
<body><p>Lisage - build the front with `npm run build --prefix web` to embed the real assets.</p></body></html>";

fn main() {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set"));
    let dist = manifest_dir.join("../../web/dist");
    if !dist.join("index.html").exists() {
        fs::create_dir_all(&dist).expect("create web/dist");
        fs::write(dist.join("index.html"), PLACEHOLDER).expect("write placeholder index.html");
        println!(
            "cargo:warning=web/dist was missing; embedded a placeholder - run `npm run build --prefix web` for the real front"
        );
    }
    println!("cargo:rerun-if-changed=../../web/dist");
}
