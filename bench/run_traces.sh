#!/usr/bin/env bash
# Runs every (tool, engine, model) configuration of the PNML reach lane and
# writes one schema-v2 trace JSON per configuration into bench/traces/,
# plus bench/traces/MANIFEST.json (git revisions, host, timestamp).
#
# For each configuration: 1 warmup, then 10 repetitions with stats ON
# (counters are medians over the 10), then 10 repetitions with stats OFF
# (wall time, median in time_stats_off_ms). The per-run v2 JSON lines are
# emitted on stderr by the confrontation binary (REACH_STATS=1); this
# script aggregates them with an embedded Python snippet.
#
# Usage: bench/run_traces.sh [path-to-confrontation-binary]
set -euo pipefail

BINARY="${1:-./target/release/confrontation}"
HERE="$(cd "$(dirname "$0")" && pwd)"
TRACES="$HERE/traces"
mkdir -p "$TRACES"

MODELS=(
  "erk-000001:crates/bench/models/erk-000001.pnml"
  "philosophers-n6:crates/bench/models/philosophers-n6.pnml"
  "philosophers-n10:crates/bench/models/philosophers-n10.pnml"
)
ENGINES=(frontier merged relprod saturation-jacobi saturation-chained)
REPEATS=10

run_one() {
  # $1 engine, $2 model path, $3 stats on/off; prints the v2 JSON line on stdout
  local engine="$1" model="$2" stats="$3"
  if [ "$stats" = "on" ]; then
    REACH_STATS=1 REACH_ENGINE="$engine" "$BINARY" measure-charge pnml-reach "$model" 2>&1 >/dev/null \
      | grep '"schema":"v2"'
  else
    REACH_ENGINE="$engine" "$BINARY" measure-charge pnml-reach "$model" 2>/dev/null \
      | grep '"tool":"lisage"'
  fi
}

for engine in "${ENGINES[@]}"; do
  for entry in "${MODELS[@]}"; do
    name="${entry%%:*}"
    model="${entry#*:}"
    # Warmup (not recorded).
    run_one "$engine" "$model" off >/dev/null
    stats_on=()
    for _ in $(seq "$REPEATS"); do
      stats_on+=("$(run_one "$engine" "$model" on)")
    done
    times_off=()
    for _ in $(seq "$REPEATS"); do
      line="$(run_one "$engine" "$model" off)"
      times_off+=("$(printf '%s' "$line" | python3 -c 'import json,sys; print(json.load(sys.stdin)["time_ms"])')")
    done
    python3 - "$engine" "$name" "$TRACES" "${stats_on[@]}" -- "${times_off[@]}" <<'PYEOF'
import json, statistics, sys

engine, model_name, traces_dir = sys.argv[1], sys.argv[2], sys.argv[3]
stats_runs = [json.loads(line) for line in sys.argv[4:4 + 10]]
sep = sys.argv.index("--")
times_off = [float(value) for value in sys.argv[sep + 1:]]

first = stats_runs[0]
median_time = statistics.median(run["time_ms"] for run in stats_runs)

ops = {}
for run in stats_runs:
    for op in run["ops"]:
        entry = ops.setdefault(op["op"], {"calls": 0, "hits": 0, "misses": 0, "nodes": 0, "time_ms": 0.0})
        for key in ("calls", "hits", "misses", "nodes", "time_ms"):
            value = op.get(key)
            if value is not None:
                entry[key] += value
# medians over the 10 runs, per op
ops_out = []
for name in sorted(ops):
    per_run = [[op.get("calls"), op.get("hits"), op.get("misses"), op.get("nodes"), op.get("time_ms")]
               for run in stats_runs for op in run["ops"] if op["op"] == name]
    calls = statistics.median(run[0] or 0 for run in per_run)
    hits = statistics.median(run[1] or 0 for run in per_run)
    misses = statistics.median(run[2] or 0 for run in per_run)
    nodes = statistics.median(run[3] or 0 for run in per_run)
    time_ms = statistics.median(run[4] or 0.0 for run in per_run)
    ops_out.append({"op": name, "calls": int(calls), "hits": int(hits), "misses": int(misses),
                    "nodes": int(nodes), "time_ms": round(time_ms, 3)})

firings = []
for run in stats_runs:
    for firing in run.get("firings_by_level", []):
        key = (firing["level"], firing["transition"])
        if not any(f["level"] == key[0] and f["transition"] == key[1] for f in firings):
            firings.append({"level": key[0], "transition": key[1], "firings": 0})
for firing in firings:
    values = [f["firings"] for run in stats_runs for f in run.get("firings_by_level", [])
              if f["level"] == firing["level"] and f["transition"] == firing["transition"]]
    firing["firings"] = int(statistics.median(values))

out = {
    "schema": "v2",
    "tool": "lisage",
    "engine": engine,
    "model": model_name,
    "charge": first["charge"],
    "parameters": first.get("parameters", {}),
    "stats_enabled": True,
    "repeats": len(stats_runs),
    "time_ms": round(median_time, 3),
    "time_min_ms": round(min(run["time_ms"] for run in stats_runs), 3),
    "time_max_ms": round(max(run["time_ms"] for run in stats_runs), 3),
    "time_stats_off_ms": round(statistics.median(times_off), 3),
    "ops": ops_out,
    "firings_by_level": firings,
}
with open(f"{traces_dir}/lisage-{engine}-{model_name}.json", "w") as handle:
    json.dump(out, handle, indent=2)
    handle.write("\n")
PYEOF
    echo "wrote $TRACES/lisage-$engine-$name.json"
  done
done

{
  printf '{\n  "schema": "v2",\n'
  printf '  "lisage_rev": "%s",\n' "$(git rev-parse HEAD)"
  printf '  "lisage_branch": "%s",\n' "$(git rev-parse --abbrev-ref HEAD)"
  printf '  "host": "%s",\n' "$(uname -srm)"
  printf '  "timestamp": "%s"\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf '}\n'
} > "$TRACES/MANIFEST.json"
echo "wrote $TRACES/MANIFEST.json"
