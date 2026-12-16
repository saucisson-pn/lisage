#!/usr/bin/env bash
# Tests for tools/relation_constants.py (M11-3, issue #162): the
# simulator must reproduce the two pinned cross-check pairs of the
# corpus before it is trusted with a new charge. Run:
# tools/test_relation_constants.sh
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
script=tools/relation_constants.py
failures=0

check() {
    local name=$1 expected=$2 actual=$3
    if [ "$expected" = "$actual" ]; then
        echo "ok   ${name}"
    else
        echo "FAIL ${name}: expected [${expected}] got [${actual}]"
        failures=$((failures + 1))
    fi
}

# 1. The corpus pins reproduce exactly: SwimmingPool-1 (the light
# real charge) and erk-000001 (the heavy one). The erk pass walks a
# 2^22 table in pure Python: about a minute, the price of the
# strongest validation available outside the Rust toolchain.
swimming=$(python3 "$script" crates/bench/models/SwimmingPool-1.pnml)
check "swimmingpool-1 nodes" "1859" "$(printf '%s\n' "$swimming" | sed -n 's/^nodes=//p')"
check "swimmingpool-1 satisfactions" "1408" "$(printf '%s\n' "$swimming" | sed -n 's/^satisfactions=//p')"
erk=$(python3 "$script" crates/bench/models/erk-000001.pnml)
check "erk-000001 nodes" "9721" "$(printf '%s\n' "$erk" | sed -n 's/^nodes=//p')"
check "erk-000001 satisfactions" "8672" "$(printf '%s\n' "$erk" | sed -n 's/^satisfactions=//p')"

# 2. A wrong pin is rejected loudly: the expectation flags must be
# able to fail, or a mutation of the tool could pass by ignoring
# them.
if python3 "$script" crates/bench/models/SwimmingPool-1.pnml --expect-nodes 1858 >/dev/null 2>&1; then
    echo "FAIL wrong pin accepted"
    failures=$((failures + 1))
else
    echo "ok   wrong pin rejected"
fi

if [ "$failures" -ne 0 ]; then
    echo "${failures} failure(s)"
    exit 1
fi
echo "all relation-constant checks passed"
