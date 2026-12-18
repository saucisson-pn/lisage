# Operation traces of the PNML reach lane (schema v2)

One JSON file per (tool, engine, model) configuration, produced by
`bench/run_traces.sh`, plus `MANIFEST.json` (git revisions, host,
timestamp). The files v1 of M11-8 (schema absent, `ops` without
`hits`/`misses`) still parse: every v2 reader must accept a missing
`schema` field as v1.

## Conventions

- `hits` and `misses` are `null` when not instrumentable (the field
  exists everywhere, explicitly `null`, so an absence is distinguishable
  from 0). `misses = calls - hits` when both are measured.
- `time_ms` per op is inclusive (nested calls count in their caller);
  the root `time_ms` is the median over the repeats.
- `repeats`: 1 warmup (not recorded), then 10 repetitions with stats ON
  (counters are medians over the 10), then 10 repetitions with stats OFF
  (wall time, median in `time_stats_off_ms`).
- `firings_by_level` is filled only by the lisage saturation engines:
  `firings_by_level[i]` counts the firings of transition `i` at level
  `level` - the datum that checks the Top invariant (a transition never
  appears above its top level).
- Engines: `frontier` (default), `merged`, `relprod`,
  `saturation-jacobi`, `saturation-chained`.
