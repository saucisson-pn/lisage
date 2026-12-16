#!/usr/bin/env python3
"""Layering check (`make imports`, fast front of probe-merge).

Onion rule (engineering-rules B1): a crate may only depend on crates of
its own layer or lower. Layer map (bottom-up):
  0: lang, algebra - 1: plan - 2: core - 3: backend, reader - 4: web - 5: bench
Only [dependencies] are checked, not dev-dependencies.
"""

import re
import sys
from pathlib import Path

LAYERS = {
    "lisage-lang": 0,
    "lisage-algebra": 0,
    "lisage-plan": 1,
    "lisage-core": 2,
    "lisage-backend": 3,
    "lisage-reader": 3,
    "lisage-web": 4,
    "lisage-bench": 5,
}


def crate_dependencies(manifest_text: str) -> set:
    """Every lisage crate named in a dependencies section of the manifest.

    Covers the plain `[dependencies]` table, target-specific sections
    (`[target.'cfg(...)'.dependencies]`, which still violate the
    onion) and both legal spellings of a path dependency: the direct
    `lisage-core = { path = ... }` and the workspace-inherited
    `lisage-core.workspace = true`, plus renamed dependencies
    (`alias = { package = "lisage-core", ... }`). Dev-dependencies are
    exempt: they never reach the shipped artifact.
    """
    found = set()
    in_dependencies = False
    for raw_line in manifest_text.splitlines():
        line = raw_line.strip()
        if line.startswith("["):
            header = line.strip("[]")
            in_dependencies = (
                header == "dependencies" or header.startswith("dependencies.")
            ) and not header.endswith("dev-dependencies")
            continue
        if not in_dependencies or "=" not in line:
            continue
        key, _, value = line.partition("=")
        package = re.search(r'package\s*=\s*"(lisage-[a-z]+)"', value)
        if package:
            found.add(package.group(1))
            continue
        direct = re.fullmatch(r"(lisage-[a-z]+)(?:\.workspace)?", key.strip())
        if direct:
            found.add(direct.group(1))
    return found


def main() -> None:
    """Fail if any crate depends on a lisage crate of a higher layer."""
    root = Path(__file__).resolve().parent.parent
    failures = 0
    for manifest in sorted(root.glob("crates/*/Cargo.toml")):
        text = manifest.read_text()
        name_match = re.search(r'name = "(lisage-[a-z]+)"', text)
        if name_match is None:
            print(f"FAIL {manifest.name}: no lisage crate name found")
            failures += 1
            continue
        name = name_match.group(1)
        own = LAYERS[name]
        for dependency in sorted(crate_dependencies(text)):
            if LAYERS[dependency] > own:
                print(
                    f"FAIL {name} (layer {own}) depends on {dependency} (layer {LAYERS[dependency]})"
                )
                failures += 1
    if failures:
        sys.exit(1)
    print("imports: layering ok")


if __name__ == "__main__":
    main()
