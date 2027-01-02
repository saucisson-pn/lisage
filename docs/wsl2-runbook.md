# WSL2 bounded-memory runbook (roadmap amendment 2.2.8)

Owner directive of 2027-01-01, roadmap section 2.2 item 8, recorded in
ADR-0101. This runbook is normative for every compilation, test suite,
and benchmark campaign run on a WSL2 development machine. Other
environments (CI runners, native Linux) are documented separately and
do not inherit these numbers.

## The rule

The development agent works in WSL2 with memory limited by the host
machine and its configuration. **No value is assumed**: the limit is
recorded on each machine before heavy work (machine record below). The
agent reserves headroom for WSL2, the system, and its own processes,
then sets a per-job cap and a global budget from the available memory
and the measured job peak.

**Sequential mode is the default**: one heavy task at a time
(compilation, test suite, or campaign), build jobs and test threads
limited to one, no background builds or benchmarks, no multiple
consumer agents in parallel. Parallelism is enabled only for an
explicit need, with a worker count justified by the budget and a
memory cap applied to the process and its children. In case of doubt,
the agent remains sequential and reduces the load. Multithread
measurements (roadmap section 3.7) follow this exception and stay
separate from sequential measurements.

## Machine record - this machine (measured 2027-01-01)

| Field | Value | Source |
| ----- | ----- | ------ |
| Environment | WSL2, kernel `6.6.87.2-microsoft-standard-WSL2` | `/proc/version` |
| Host configuration | `.wslconfig`: `memory=10GB`, `swap=4GB` | `/mnt/c/Users/Utilisateur/.wslconfig` |
| Memory cap (WSL2) | 10182840 kB total (9.71 GiB) | `/proc/meminfo` MemTotal |
| Available at record time | 8193592 kB (7.81 GiB) | `/proc/meminfo` MemAvailable |
| Swap | 4194304 kB (4.00 GiB), fully free | `/proc/meminfo` SwapTotal/SwapFree |
| CPUs visible | 16 | `nproc` |
| Concurrent load at record time | load average 0.63 / 0.46 / 0.39 | `uptime` |
| cgroup | v2 mounted; `memory.max` not exposed at the cgroup root on this distribution | `/sys/fs/cgroup` |

**Budget derived from this record** (re-derived on every machine and
after any host configuration change):

- **Reserved headroom: 2.5 GiB** - WSL2 system, Windows-side services,
  and the agent's own processes.
- **Global heavy-work budget: 5 GiB** - at most one heavy job family
  consumes this at any moment. The arithmetic is checked against the
  measured availability: 7.81 GiB available minus the 2.5 GiB headroom
  leaves 5.31 GiB usable, so the 5 GiB budget keeps a 0.31 GiB margin
  below the usable remainder (headroom + budget = 7.5 GiB <= 7.81 GiB
  available).
- **Per-job cap: 4 GiB default** - below the global budget so the
  runner, the system, and file caches keep room; raised or lowered per
  job only from a measured job peak, with the reason recorded.
- **Sequential defaults**: 1 build job, 1 test thread, no background
  heavy work, one campaign at a time.
- **Enforcement**: `memory.max` is not exposed at the cgroup root here.
  The runner applies `RLIMIT_AS` independently to each process plus the
  monitoring loop below; neither mechanism is an aggregate kernel cap
  on group RSS. The global budget is enforced by the campaign lock and
  sequential mode, not by the kernel.

## The bounded runner

`tools/memory_runner/src/memory_runner.py` (stdlib only) implements the
safeguards; `make run-bounded CAP_MIB=<n> CMD=<command>` wraps it. The
Make target passes both values as quoted environment-backed arguments;
`CMD` is split with `shlex` and executed directly, never through a
shell, so shell control operators cannot escape the runner. Invalid or
missing invocation values make the runner exit with code 4, distinct
from lock refusal (code 2) and memory stop (code 3). These are runner
codes: GNU make maps every recipe failure to its own generic status 2
and prints the runner code in its diagnostic, so make consumers use the
event record, not make's status, to distinguish failure classes.
On WSL2, `make check` and `make tools-test` are building blocks: invoke
them as `CMD` inside `make run-bounded`, never directly for heavy work.
CI runners are separate and do not inherit this machine's numbers.

- **Process group**: the command runs in its own process group; memory
  is summed over members of that group from `/proc`. A descendant that
  deliberately calls `setsid` leaves the group and escapes this
  accounting and cleanup; an external supervisor is required for such
  workloads.
- **Hard limit when permitted**: `RLIMIT_AS` at the cap is applied
  independently to each process before exec; it is not an aggregate
  group-RSS limit. When the system refuses it, the run continues under
  monitoring only and a `hard-limit-unavailable` event is recorded.
  `RLIMIT_AS` limits virtual address space, not just RSS: a runtime
  with a large virtual cage reservation (observed with Vibe/Oilpan's
  CagedHeap) can abort under a 4 GiB limit while its RSS is below
  100 MiB. Such workloads use the runner's `--no-hard-limit` mode and
  remain under RSS monitoring; no hard-cap claim is made for them.
- **Monitoring and clean stop**: the runner polls the group's resident
  memory; at the soft threshold (90% of the cap by default) it stops
  the group cleanly - SIGTERM, grace period, then SIGKILL - and exits
  with the distinct code 3, even when the group leader has just exited.
  The threshold remains a finite positive float, so a tiny valid
  fraction is never truncated to zero. Polling is best-effort and can
  miss a short-lived spike between two samples, including aggregate RSS
  across processes that each remain below their own `RLIMIT_AS`; no
  strict aggregate cap is claimed.
- **Child cleanup**: on a handled exit the runner signals the group,
  waits for active members, and reaps the direct child even when group
  cleanup itself fails. Survivors on the normal path are killed and an
  `orphan-cleanup` event is recorded. If members survive or the direct
  child cannot be reaped, the runner raises a typed error and preserves
  both the original and cleanup failures in the exception chain; an
  external supervisor is then required, so no unconditional
  no-survivor claim is made after a cleanup failure. The child restores
  the parent's original signal mask before exec, allowing its SIGTERM
  handler to run during the grace period. `SIGTERM`, `SIGHUP`, and
  `SIGINT` enter the same cleanup path and exit with
  `128 + signal number`. On an exception, further catchable signals are
  blocked and pending duplicates ignored until group cleanup and the
  direct-child reap finish, so a second signal cannot skip cleanup. `SIGKILL` cannot be caught in user space: an
  external supervisor must kill the recorded process group after such
  a kill. The runner waits for active members after `SIGKILL` and
  raises an error if any survive; zombies are distinguished from live
  processes.
- **Campaign lock**: an exclusive `flock` on the default lock file
  (`$XDG_CACHE_HOME/lisage/memory-campaign.lock`, or
  `~/.cache/lisage/memory-campaign.lock`) refuses a second concurrent
  bounded run (exit code 2, `lock-refused` event). The default path is
  per-user and **machine-wide** - shared across checkouts - so two
  checkouts cannot consume the budget together. A relative
  `XDG_CACHE_HOME` is anchored at the user's home, not at each checkout.
  `--lock-file` overrides it; `LISAGE_MEMORY_LOCK_FILE` and
  `LISAGE_MEMORY_RECORD_FILE` isolate test runs.
- **OOM recording**: every run appends JSON-lines events to
  `.loop/memory-events.jsonl` (`start`, `completed`, `clean-stop`,
  `oom-suspected` when the group leader dies by SIGKILL,
  `orphan-cleanup`, `lock-refused`, `error` with `signal_number` for a
  catchable signal). An observed external leader SIGKILL is recorded
  exactly once, immediately and before orphan cleanup or `completed`, so
  a later write failure cannot erase it; `wait()` is checked as well as
  `poll()`. The runner distinguishes its own cleanup SIGKILL from an
  external OOM, so a simultaneous high RSS sample cannot hide the OOM
  event behind `clean-stop`. Every entry carries
  `schema_version: 1`; the
  versioned reader rejects missing, boolean, and unknown versions.
  Every event carries the cap (`cap_mib`); events emitted once sampling
  has begun also carry the peak RSS (`peak_rss_mib`). A descendant OOM
  already reaped by its parent is not observable through `/proc`; an
  external supervisor is required before claiming that every descendant
  OOM was recorded. The recorded command is redacted: URL credentials
  never appear, `--flag=value` keeps only the flag name with a redacted
  value, and any sensitive form without `=` is fully redacted together
  with the following value.

## Benchmark recording duties

Every benchmark campaign records: the host machine, the WSL2 cap, the
available memory, swap, threads, and the concurrent load at campaign
time (the machine record above, re-measured). Final comparisons use
the same memory cap for lisage and every witness, or draw no global
victory conclusion.

## OOM response procedure

On an OOM, budget exceedance, or excessive memory pressure:

1. Stop the workloads and clean up the processes (the runner's group
   cleanup; verify with `process_group_members` that nothing survives).
2. Return to serial mode; reduce workers and workload sizes.
3. Re-evaluate the machine budget (re-measure the machine record).
4. Record the OOM event; it stays on the record.

Compensating by weakening tests or increasing parallelism is forbidden.
If the same memory cap cannot be applied to the witnesses, the global
comparison is inconclusive.

## Safeguard evidence

- `make run-bounded CAP_MIB=4096 CMD="make tools-test"` runs the
  runner's unittest suite under a recorded cap: lock refusal
  (held handle and a real concurrent process), hard limit refusing an
  allocation above the cap with the contrast case succeeding without
  it, clean stop near an artificially low cap with a `sleep` grandchild
  proving no orphan process survives, a real `SIGTERM` sent to the
  runner alone proving group cleanup and lock release, and the `/proc`
  group scanning.
- Live demonstration on this machine (2027-01-01): a disposable memory
  hog under an artificially low cap was stopped cleanly by the monitor
  (exit 3, `clean-stop` event, no surviving process), and a second
  concurrent invocation was refused by the campaign lock (exit 2,
  `lock-refused` event). The demonstration transcript is in the pull
  request body of the amendment.
