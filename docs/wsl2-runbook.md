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

## Machine record - this machine (measured 2027-01-02)

| Field | Value | Source |
| ----- | ----- | ------ |
| Host machine | `DESKTOP-RKOV1F0`, Windows 10.0.19045; OEM model field `To Be Filled By O.E.M.` | PowerShell `Get-CimInstance Win32_ComputerSystem` and `Win32_OperatingSystem` |
| Environment | WSL2, kernel `6.18.58.1-microsoft-standard-WSL2` | `/proc/version` |
| Host configuration | no `.wslconfig` in the Windows profile; the effective cap is measured below rather than assumed | PowerShell `Test-Path "$env:USERPROFILE\.wslconfig"` |
| Memory cap (WSL2) | 3979824 kB total (3.80 GiB) | `/proc/meminfo` MemTotal |
| Available at record time | 2849164 kB (2.72 GiB) | `/proc/meminfo` MemAvailable |
| Swap | 1048576 kB (1.00 GiB), 1048296 kB free | `/proc/meminfo` SwapTotal/SwapFree |
| CPUs visible | 4 | `nproc` |
| Threads measured | 168 threads across 35 visible processes | sum of `/proc/<pid>/status` `Threads:` |
| Concurrent load at record time | load average 0.69 / 0.75 / 0.77 | `/proc/loadavg` |
| cgroup | v2; root `memory.max` reads `max` and is not writable by uid 1000, so it provides no user-enforced aggregate cap | `/sys/fs/cgroup/memory.max`, `test -w` |

**Budget derived from this record** (re-derived on every machine and
after any host configuration change):

- **Reserved headroom: 1 GiB** - WSL2 system, Windows-side services,
  and the agent's own processes.
- **Global heavy-work budget: 1 GiB** - at most one heavy job family
  consumes this at any moment. The arithmetic is checked against the
  measured availability: 2.72 GiB available minus the 1 GiB headroom
  leaves 1.72 GiB usable, so the 1 GiB budget keeps a 0.72 GiB margin
  below the usable remainder (headroom + budget = 2 GiB <= 2.72 GiB
  available).
- **Per-job cap: 768 MiB default** - below the global budget so the
  runner, the system, and file caches keep room; raised or lowered per
  job only from a measured job peak, with the reason recorded.
- **Sequential defaults**: 1 build job, 1 test thread, no background
  heavy work, one campaign at a time.
- **Enforcement**: root `memory.max` is `max` and not writable by the
  development user here. The runner applies `RLIMIT_AS` independently
  to each process plus the monitoring loop below; neither mechanism is
  an aggregate kernel cap on group/session RSS. The global budget is
  enforced by the campaign lock and sequential mode, not by the kernel.

## The bounded runner

`tools/memory_runner.py` (stdlib only) implements the safeguards;
`make run-bounded CAP_MIB=<n> CMD=<command>` wraps it. The Make target
captures both command-line values with `$(value …)` into simply-expanded
`LISAGE_CAP_MIB` and `LISAGE_CMD` variables, exports only those variables,
and unexports `CMD` and `CAP_MIB` before any Make `shell` function. The
recipe references only the environment variable names, so normal echo and
`make -n` cannot print secret values, and parent Make functions such as
`$(shell …)` are never evaluated. `CMD` is split with `shlex` and
executed directly, never through a shell, so shell control operators
cannot escape the runner. Invalid or
missing invocation values make the runner exit with code 4, distinct
from lock refusal (code 2) and memory stop (code 3). These are runner
codes: GNU make maps every recipe failure to its own generic status 2
and prints the runner code in its diagnostic, so make consumers use the
event record, not make's status, to distinguish failure classes.
On WSL2, `make check` and `make tools-test` are building blocks: invoke
them as `CMD` inside `make run-bounded`, never directly for heavy work.
CI runners are separate and do not inherit this machine's numbers.

- **Process group and session**: the command runs in its own session and
  process group; memory is summed over members of both the original
  group and that session from `/proc`. A descendant that calls `setpgid`
  moves to another group but remains in the tracked session, so it stays
  under accounting and cleanup. A descendant that deliberately calls
  `setsid` leaves that session and escapes this accounting and cleanup;
  an external supervisor is required for such workloads.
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
  Once that threshold has triggered the stop, a later descendant SIGKILL
  observation alone does not change the exit attribution; it still emits
  `oom-suspected` alongside `clean-stop`. An external leader SIGKILL that
  the runner did not send still takes precedence. The threshold remains a
  finite positive float, so a tiny valid
  fraction is never truncated to zero. Polling is best-effort and can
  miss a short-lived spike between two samples, including aggregate RSS
  across processes that each remain below their own `RLIMIT_AS`; no
  strict aggregate cap is claimed.
- **Child cleanup**: on a handled exit the runner signals the original
  group and any same-session regrouped members, waits for active members,
  and reaps the direct child even when group
  cleanup itself fails. Survivors on the normal path are killed and an
  `orphan-cleanup` event is recorded. If members survive or the direct
  child cannot be reaped, the runner raises a typed error and preserves
  both the original and cleanup failures in the exception chain; an
  external supervisor is then required, so no unconditional
  no-survivor claim is made after a cleanup failure. The child restores
  the parent's original signal mask before exec, allowing its SIGTERM
  handler to run during the grace period. `SIGTERM`, `SIGHUP`, and
  `SIGINT` enter the same cleanup path and exit with
  `128 + signal number`; handlers are installed before record-directory
  and lock setup. On an exception, further catchable signals are
  blocked and pending duplicates ignored until group cleanup and the
  direct-child reap finish, so a second signal cannot skip cleanup. `SIGKILL` cannot be caught in user space: an
  external supervisor must kill the recorded process group and session
  after such a kill. The runner waits for active members after `SIGKILL` and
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
  `LISAGE_MEMORY_RECORD_FILE` isolate test runs. Lock and record paths
  that resolve to the same file or inode are refused before either is
  opened. Both paths are opened in append mode, never with truncation,
  and each holds a non-blocking exclusive `flock` for the whole campaign.
  If either path is already locked, the second run exits 2; swapping the
  two paths between processes therefore cannot truncate the active
  journal or let both workloads run. Path-comparison and setup failures
  use the typed runner-error path instead of escaping with a traceback.
- **OOM recording**: every run appends JSON-lines events to
  `.loop/memory-events.jsonl` (`start`, `completed`, `clean-stop`,
  `oom-suspected` when a leader or visible descendant dies by SIGKILL,
  `orphan-cleanup`, `lock-refused`, `error` with `signal_number` for a
  catchable signal). An observed external leader or descendant SIGKILL
  is recorded exactly once before `orphan-cleanup`, `completed`, or
  `clean-stop`;
  `orphan-cleanup` is emitted after the group stop, so observations made
  during that stop precede it. The recorded flag is set before calling
  the sink, preventing a signal after an append from duplicating the
  event; a failed write remains an explicit journal limitation rather
  than an atomicity guarantee. `wait()` is checked as well as `poll()`,
  and zombie wait statuses are read from
  `/proc` for descendants in the tracked group/session. The runner
  distinguishes its own cleanup SIGKILL from an external OOM by recording
  the target PIDs before each runner signal and excluding their later
  zombies from external attribution. Observation continues during and
  after orphan cleanup, and the final events are decided only after
  those observations. A simultaneous high RSS sample or a late external
  death therefore cannot be hidden: the journal can contain both
  `oom-suspected` and `clean-stop`, while the threshold-triggered exit
  remains code 3 unless `wait()` shows an external leader SIGKILL that the
  runner did not send. Attribution is
  best-effort: an external SIGKILL arriving after the last pre-signal
  observation and before the runner's own SIGKILL cannot be distinguished
  through `wait()`; that residual race requires an external supervisor
  for strict attribution. Every entry carries `schema_version: 1`; the versioned
  reader rejects missing, boolean, and unknown versions. Every event
  carries the cap (`cap_mib`); events emitted once sampling has begun
  also carry the peak RSS (`peak_rss_mib`). A descendant OOM already
  reaped by its parent before a sample is not observable through
  `/proc`; an external supervisor is required before claiming a literal
  guarantee for that unobservable case. The recorded command and error
  messages are redacted: URL userinfo and sensitive query/fragment values
  never appear, parameter names are percent-decoded to a stable form
  before matching, dotted separator forms are recognized, and
  `--flag=value` keeps only the flag name with a redacted value. Sensitive
  long forms without `=` and the conventional short flags `-p`, `-P`,
  `-k`, `-K`, `-t`, and `-T` are redacted in separated and attached forms.
  Argument-error text that requires redaction is fully masked rather than
  guessing original argv boundaries; unparseable quoting is also fully
  masked. Error-text redaction covers both raw argv values and their
  `repr()` forms, so escaped newlines, tabs, carriage returns, and other
  control characters cannot disclose a sensitive value through `OSError`.
  A journal I/O failure is printed without a traceback and never
  replaces the primary lock-refusal, runner-error, or signal exit code.
  Spawn failures, including `subprocess.SubprocessError` in monitoring-only
  mode or during the hard-limit retry, become typed runner errors with
  their cause preserved. A catchable signal anywhere in error reporting,
  including redaction and stderr output, takes precedence, exits with
  `128 + signal number`, and records `signal_number` when the journal is
  writable. After the first such signal, duplicate catchable signals are
  ignored until the error event is written so a signal storm cannot starve
  reporting; an unwritable journal remains an explicit stderr limitation
  rather than a false success.
- **Hard-limit refusal is not an observed OOM kill**: an `RLIMIT_AS`
  allocation refusal, such as a Python `MemoryError`, reaches the parent
  only as an ordinary nonzero child exit, indistinguishable from any
  other nonzero exit without child instrumentation. The runner records
  `hard_limit: true` at `start` and the nonzero `exit_code` at `completed`;
  it does not mislabel that refusal as `oom-suspected`. This is the
  required low-cap refusal before OOM, not proof that an OOM kill occurred.
  Attributing such allocation failures to memory requires child
  instrumentation or an external supervisor.

## Benchmark recording duties

Every benchmark campaign records: the host machine, the WSL2 cap, the
available memory, swap, threads, and the concurrent load at campaign
time (the machine record above, re-measured). Final comparisons use
the same memory cap for lisage and every witness, or draw no global
victory conclusion.

## OOM response procedure

On an observed OOM kill, budget exceedance, or excessive memory pressure:

1. Record the observation immediately and preserve it; the runner emits
   `oom-suspected` for an observable SIGKILL before orphan cleanup,
   `completed`, or `clean-stop`. A hard-limit allocation refusal instead
   keeps its honest nonzero `completed` record, as distinguished above.
2. Stop the workloads and clean up the processes (the runner's group and
   session cleanup; verify with `process_group_members` that nothing
   survives).
3. Return to serial mode; reduce workers and workload sizes.
4. Re-evaluate the machine budget (re-measure the machine record).

Compensating by weakening tests or increasing parallelism is forbidden.
If the same memory cap cannot be applied to the witnesses, the global
comparison is inconclusive.

## Safeguard evidence

- `make run-bounded CAP_MIB=768 CMD="make tools-test"` runs the
  runner's unittest suite under a recorded cap: lock refusal
  (held handle and a real concurrent process), hard limit refusing an
  allocation above the cap with the contrast case succeeding without
  it, clean stop near an artificially low cap with a `sleep` grandchild
  proving no orphan process survives, a real `SIGTERM` sent to the
  runner alone proving group cleanup and lock release, `/proc` group
  scanning, a real descendant SIGKILL recorded while the leader exits
  zero, and a real `setpgid` descendant cleaned after leader exit.
- Live demonstration on this machine (2027-01-01): a disposable memory
  hog under an artificially low cap was stopped cleanly by the monitor
  (exit 3, `clean-stop` event, no surviving process), and a second
  concurrent invocation was refused by the campaign lock (exit 2,
  `lock-refused` event). The demonstration transcript is in the pull
  request body of the amendment.
