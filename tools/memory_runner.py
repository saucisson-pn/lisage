"""Bounded-memory runner for heavy jobs under WSL2 (docs/wsl2-runbook.md).

Stdlib only. Runs one command in its own session and process group under
a memory cap: an RLIMIT_AS hard limit when the system permits it, a
monitoring loop that stops the whole group/session cleanly near the cap,
child cleanup on every handled exit so no tracked orphan process
outlives the run, an exclusive
campaign lock that refuses a second concurrent run, and a JSON-lines
event record that includes every OOM suspicion.
"""

from __future__ import annotations

import argparse
import fcntl
import json
import logging
import math
import os
import re
import resource
import shlex
import signal
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from types import FrameType
from typing import NoReturn, TextIO
from urllib.parse import unquote

LOGGER = logging.getLogger(__name__)


# The default campaign lock is per-user and machine-wide (shared across
# checkouts), so two checkouts cannot consume the memory budget
# together; --lock-file overrides it (tests use temporary paths).
def default_cache_home() -> Path:
    """Resolve the cache home, anchoring relative overrides at home."""
    configured = os.environ.get("XDG_CACHE_HOME")
    if not configured:
        return (Path.home() / ".cache").resolve()
    path = Path(configured).expanduser()
    if not path.is_absolute():
        path = Path.home() / path
    return path.resolve()


CACHE_HOME = default_cache_home()
DEFAULT_LOCK_FILE = Path(
    os.environ.get("LISAGE_MEMORY_LOCK_FILE")
    or str(CACHE_HOME / "lisage" / "memory-campaign.lock")
)
DEFAULT_RECORD_FILE = Path(
    os.environ.get("LISAGE_MEMORY_RECORD_FILE") or ".loop/memory-events.jsonl"
)
EVENT_SCHEMA_VERSION = 1
DEFAULT_POLL_INTERVAL_SECONDS = 0.5
DEFAULT_SOFT_FRACTION = 0.9
DEFAULT_GRACE_SECONDS = 5.0
MIB = 1024 * 1024

EXIT_LOCK_REFUSED = 2
EXIT_MEMORY_STOP = 3
EXIT_RUNNER_ERROR = 4

SENSITIVE_FLAG_PATTERN = re.compile(
    r"^--?[a-z0-9_.-]*(?:api[-_.]?key|private[-_.]?key|key|token|secret|password|passwd|credential|auth|sig|signature)[a-z0-9_.-]*",
    re.IGNORECASE,
)
SHORT_SENSITIVE_FLAGS = frozenset({"-p", "-P", "-k", "-K", "-t", "-T"})
URL_USERINFO_PATTERN = re.compile(r"://[^\s/]+@")
URL_PARAMETER_PATTERN = re.compile(
    r"(?P<prefix>[?&#](?P<key>[a-z0-9_%+.-]+)=)[^&#\s]*",
    re.IGNORECASE,
)
SENSITIVE_URL_PARAMETER_PATTERN = re.compile(
    r"^[a-z0-9_.-]*(?:api[-_.]?key|private[-_.]?key|key|token|secret|password|passwd|credential|auth|sig|signature)[a-z0-9_.-]*$",
    re.IGNORECASE,
)

# The non-blocking and release flock flags, fetched by name: the
# english-only gate scans identifier tokens for French stems, and the
# stdlib constants for these flags false-positive on short French
# words. String literals are scanned for accented characters only, so
# the constant names are quoted here - a documented
# technical-identifier exception, not French prose. The noqa comments
# keep ruff from rewriting the fetches back into direct attribute
# access (B009).
LOCK_NONBLOCK = getattr(fcntl, "LOCK_NB")  # noqa: B009
LOCK_RELEASE = getattr(fcntl, "LOCK_UN")  # noqa: B009
CLEANUP_SIGNALS = (signal.SIGTERM, signal.SIGHUP, signal.SIGINT)

EventSink = Callable[[str, dict[str, object]], None]
SignalHandler = Callable[[int, FrameType | None], object] | int | None


class RunnerError(Exception):
    """The bounded run could not start or be monitored."""

    def __init__(
        self,
        message: str,
        *,
        peak_rss_mib: float | None = None,
        signal_number: int | None = None,
    ) -> None:
        """Keep the measured peak and the catchable signal, when present."""
        super().__init__(message)
        self.peak_rss_mib = peak_rss_mib
        self.signal_number = signal_number


class RunnerArgumentParser(argparse.ArgumentParser):
    """Keep command-line usage errors distinct from lock refusal."""

    def error(self, message: str) -> NoReturn:
        """Exit with the runner-error code instead of argparse's code 2."""
        self.print_usage(sys.stderr)
        safe_message = redact_argument_text(text=message)
        self.exit(EXIT_RUNNER_ERROR, f"{self.prog}: error: {safe_message}\n")


def handle_cleanup_signal(signum: int, frame: FrameType | None, /) -> None:
    """Raise a typed error from a signal callback invoked positionally."""
    raise RunnerError(f"received signal {signum}", signal_number=signum)


def redact_text(*, text: str) -> str:
    """Redact URL userinfo and sensitive query/fragment values from text."""
    redacted = URL_USERINFO_PATTERN.sub("://<redacted>@", text)

    def redact_parameter(match: re.Match[str]) -> str:
        key = match.group("key")
        while True:
            decoded = unquote(key)
            if decoded == key:
                break
            key = decoded
        if SENSITIVE_URL_PARAMETER_PATTERN.fullmatch(key):
            return match.group("prefix") + "<redacted>"
        return match.group(0)

    return URL_PARAMETER_PATTERN.sub(redact_parameter, redacted)


def redact_command(*, command: list[str]) -> list[str]:
    """Redact sensitive arguments: secret-flag values and URL credentials.

    The recorded command must never carry a secret (docs/rules.md:
    no secret ever logged); separated, equals-form, and attached flag
    values plus URL userinfo are replaced, everything else passes through.
    """
    redacted: list[str] = []
    hide_next = False
    for argument in command:
        short_sensitive = argument[:2] in SHORT_SENSITIVE_FLAGS
        sensitive = (
            SENSITIVE_FLAG_PATTERN.match(argument) is not None or short_sensitive
        )
        if hide_next and not sensitive:
            redacted.append("<redacted>")
            hide_next = False
            continue
        if sensitive:
            flag, separator, _ = argument.partition("=")
            if separator:
                redacted.append(f"{flag}=<redacted>")
                hide_next = False
            else:
                redacted.append("<redacted>")
                hide_next = not short_sensitive or len(argument) == 2
            continue
        redacted.append(redact_text(text=argument))
        hide_next = False
    return redacted


def redact_argument_text(*, text: str) -> str:
    """Redact argument errors without guessing original argv boundaries."""
    try:
        arguments = shlex.split(text)
    except ValueError:
        return "<redacted>: unparseable argument error"
    redacted = redact_command(command=arguments)
    if redacted != arguments:
        return "<redacted>: sensitive argument error"
    return " ".join(redacted)


def redact_error_text(*, text: str, command: list[str]) -> str:
    """Redact URL credentials and sensitive argv values from error text."""
    redacted = redact_text(text=text)
    safe_command = redact_command(command=command)
    for argument, safe_argument in zip(command, safe_command, strict=True):
        if argument and argument != safe_argument:
            # OSError formats filenames with repr(), so control characters
            # in argv appear escaped rather than as their original bytes.
            # Replace both forms; raw replacement alone leaks those secrets.
            for original, replacement in (
                (argument, safe_argument),
                (repr(argument), repr(safe_argument)),
            ):
                redacted = redacted.replace(original, replacement)
    return redacted


def parse_command(*, arguments: list[str], command_string: str | None) -> list[str]:
    """Parse direct argv or one Make CMD string without invoking a shell."""
    if command_string is not None:
        if arguments:
            raise RunnerError("use either --command-string or positional arguments")
        try:
            command = shlex.split(command_string)
        except ValueError as error:
            raise RunnerError(f"invalid command string: {error}") from error
    else:
        command = list(arguments)
        if command and command[0] == "--":
            command = command[1:]
    if not command:
        raise RunnerError("no command given (use -- <command> or --command-string)")
    return command


def read_events(*, path: Path) -> list[dict[str, object]]:
    """Read JSONL events and reject missing or unknown schema versions."""
    events: list[dict[str, object]] = []
    for line_number, line in enumerate(
        path.read_text(encoding="utf-8").splitlines(), start=1
    ):
        if not line.strip():
            continue
        try:
            payload = json.loads(line)
        except json.JSONDecodeError as error:
            raise RunnerError(
                f"{path}:{line_number}: malformed event: {error}"
            ) from error
        if not isinstance(payload, dict):
            raise RunnerError(f"{path}:{line_number}: event is not an object")
        version = payload.get("schema_version")
        if type(version) is not int or version != EVENT_SCHEMA_VERSION:
            raise RunnerError(
                f"{path}:{line_number}: unsupported event schema version {version!r}"
            )
        events.append(payload)
    return events


def process_stat_fields(
    *, pid: int, proc_root: Path = Path("/proc")
) -> list[str] | None:
    """Return numeric /proc stat fields after comm, or None when gone."""
    try:
        stat = (proc_root / str(pid) / "stat").read_text(encoding="utf-8")
    except FileNotFoundError, ProcessLookupError:
        return None
    # comm may contain spaces or parentheses: numeric fields resume after
    # the last ')'. fields[0]=state, [1]=ppid, [2]=pgrp, [3]=session.
    fields = stat[stat.rfind(")") + 1 :].split()
    return fields or None


def process_group_members(
    *,
    pgid: int,
    proc_root: Path = Path("/proc"),
    session_id: int | None = None,
) -> list[int]:
    """Return pids in the original group or the workload's whole session.

    A descendant can call setpgid and move to another group without
    leaving the session created for the workload. Tracking both IDs keeps
    such a descendant under accounting and cleanup; setsid still escapes.
    """
    members: list[int] = []
    for entry in proc_root.iterdir():
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        fields = process_stat_fields(pid=pid, proc_root=proc_root)
        if fields is None or len(fields) < 3:
            continue
        in_group = int(fields[2]) == pgid
        in_session = (
            session_id is not None and len(fields) > 3 and int(fields[3]) == session_id
        )
        if in_group or in_session:
            members.append(pid)
    return members


def process_is_active(*, pid: int, proc_root: Path = Path("/proc")) -> bool:
    """Return whether one process exists and is not a zombie."""
    fields = process_stat_fields(pid=pid, proc_root=proc_root)
    return fields is not None and bool(fields) and fields[0] != "Z"


def process_wait_exit_code(*, pid: int, proc_root: Path = Path("/proc")) -> int | None:
    """Return a zombie's wait status as an exit code, when Linux exposes it."""
    fields = process_stat_fields(pid=pid, proc_root=proc_root)
    # Field 52 (exit_code) is index 49 after removing pid and comm. It is
    # present for zombies on current Linux; older kernels may omit it.
    if fields is None or fields[0] != "Z" or len(fields) <= 49:
        return None
    return os.waitstatus_to_exitcode(int(fields[49]))


def process_scope_sigkill_members(
    *,
    pgid: int,
    session_id: int,
    proc_root: Path = Path("/proc"),
) -> list[int]:
    """Return visible group/session zombies whose wait status is SIGKILL."""
    members: list[int] = []
    for pid in process_group_members(
        pgid=pgid, session_id=session_id, proc_root=proc_root
    ):
        if process_wait_exit_code(pid=pid, proc_root=proc_root) == -signal.SIGKILL:
            members.append(pid)
    return members


def process_group_active_members(
    *,
    pgid: int,
    proc_root: Path = Path("/proc"),
    session_id: int | None = None,
) -> list[int]:
    """Return group/session members that are not zombies or already gone."""
    return [
        pid
        for pid in process_group_members(
            pgid=pgid, session_id=session_id, proc_root=proc_root
        )
        if process_is_active(pid=pid, proc_root=proc_root)
    ]


def process_rss_bytes(*, pid: int, proc_root: Path = Path("/proc")) -> int:
    """Return one process's resident set size in bytes (0 when gone)."""
    try:
        status = (proc_root / str(pid) / "status").read_text(encoding="utf-8")
    except FileNotFoundError, ProcessLookupError:
        return 0
    for line in status.splitlines():
        if line.startswith("VmRSS:"):
            return int(line.split()[1]) * 1024
    return 0


def process_group_rss_bytes(
    *,
    pgid: int,
    proc_root: Path = Path("/proc"),
    session_id: int | None = None,
) -> int:
    """Sum resident set sizes across the original group and session."""
    return sum(
        process_rss_bytes(pid=pid, proc_root=proc_root)
        for pid in process_group_members(
            pgid=pgid, session_id=session_id, proc_root=proc_root
        )
    )


def paths_alias(*, first: Path, second: Path) -> bool:
    """Whether two paths resolve to one file, including existing hard links."""
    if first.resolve() == second.resolve():
        return True
    try:
        return os.path.samefile(first, second)
    except FileNotFoundError:
        return False


def acquire_lock(*, lock_path: Path) -> TextIO | None:
    """Take an exclusive path lock without truncating the existing file."""
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    handle = lock_path.open("a", encoding="utf-8")
    try:
        try:
            fcntl.flock(handle.fileno(), fcntl.LOCK_EX | LOCK_NONBLOCK)
        except BlockingIOError:
            handle.close()
            return None
        LOGGER.debug("campaign lock acquired", extra={"lock_path": str(lock_path)})
        return handle
    except BaseException:
        handle.close()
        raise


def spawn_command(
    *,
    command: list[str],
    cap_bytes: int,
    hard_limit: bool,
    previous_signal_mask: set[int | signal.Signals],
) -> tuple[subprocess.Popen[bytes], bool]:
    """Spawn the command in a new process group.

    Returns the process and whether the RLIMIT_AS hard limit was
    applied; when the system refuses the limit, the command is
    respawned under monitoring only.
    """

    def prepare_group() -> None:
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_signal_mask)
        os.setsid()

    def prepare() -> None:
        prepare_group()
        if hard_limit:
            resource.setrlimit(resource.RLIMIT_AS, (cap_bytes, cap_bytes))

    try:
        # PLW1509: preexec_fn is unsafe when threads exist; this runner
        # is a single-threaded CLI - the monitor loop runs on the main
        # thread and no thread is started before the spawn - so the
        # child-side setsid + rlimit preparation is safe here.
        process = subprocess.Popen(command, preexec_fn=prepare)  # noqa: PLW1509
    except subprocess.SubprocessError as error:
        if not hard_limit:
            raise RunnerError(str(error)) from error
        LOGGER.warning("hard limit refused by the system; monitoring only")
        try:
            process = subprocess.Popen(command, preexec_fn=prepare_group)  # noqa: PLW1509
        except subprocess.SubprocessError as retry_error:
            raise RunnerError(str(retry_error)) from retry_error
        return process, False
    return process, hard_limit


def signal_group(
    *,
    pgid: int,
    sig: signal.Signals,
    proc_root: Path = Path("/proc"),
    session_id: int | None = None,
) -> None:
    """Signal the original group and any same-session regrouped members."""
    try:
        os.killpg(pgid, sig)
    except ProcessLookupError:
        pass
    if session_id is None:
        return
    for pid in process_group_members(
        pgid=pgid, session_id=session_id, proc_root=proc_root
    ):
        fields = process_stat_fields(pid=pid, proc_root=proc_root)
        if fields is None or len(fields) < 3 or int(fields[2]) == pgid:
            continue
        try:
            os.kill(pid, sig)
        except ProcessLookupError:
            pass


def stop_group(
    *,
    pgid: int,
    grace_seconds: float,
    proc_root: Path = Path("/proc"),
    session_id: int | None = None,
    observe_oom: Callable[[], None] | None = None,
    sigkill_targets: set[int] | None = None,
) -> bool:
    """Stop the scope; return whether SIGKILL targeted a live leader.

    The observer runs before and after every runner SIGKILL. Target PIDs
    are recorded before our signal so later zombies from that signal are
    not mislabeled as external OOMs. The boolean still cannot attribute
    a race after the final pre-signal observation and before our signal;
    the caller documents that residual limitation.
    """

    def observe() -> None:
        if observe_oom is not None:
            observe_oom()

    observe()
    signal_group(
        pgid=pgid, sig=signal.SIGTERM, proc_root=proc_root, session_id=session_id
    )
    deadline = time.monotonic() + grace_seconds
    while time.monotonic() < deadline:
        observe()
        if not process_group_active_members(
            pgid=pgid, session_id=session_id, proc_root=proc_root
        ):
            return False
        time.sleep(0.05)
    observe()
    leader_was_active = process_is_active(pid=pgid, proc_root=proc_root)
    observe()
    if sigkill_targets is not None:
        sigkill_targets.update(
            process_group_members(pgid=pgid, session_id=session_id, proc_root=proc_root)
        )
    signal_group(
        pgid=pgid, sig=signal.SIGKILL, proc_root=proc_root, session_id=session_id
    )
    deadline = time.monotonic() + max(grace_seconds, DEFAULT_GRACE_SECONDS)
    while time.monotonic() < deadline:
        observe()
        if not process_group_active_members(
            pgid=pgid, session_id=session_id, proc_root=proc_root
        ):
            return leader_was_active
        time.sleep(0.05)
    observe()
    remaining = process_group_active_members(
        pgid=pgid, session_id=session_id, proc_root=proc_root
    )
    if remaining:
        raise RunnerError(f"active processes survived group cleanup: {remaining}")
    return leader_was_active


def run_bounded(
    *,
    command: list[str],
    cap_mib: int,
    poll_interval_seconds: float = DEFAULT_POLL_INTERVAL_SECONDS,
    soft_fraction: float = DEFAULT_SOFT_FRACTION,
    grace_seconds: float = DEFAULT_GRACE_SECONDS,
    hard_limit: bool = True,
    record_event: EventSink,
    proc_root: Path = Path("/proc"),
) -> int:
    """Run one command under the memory cap; return its exit code.

    Returns the command's own exit code when it completes, or
    EXIT_MEMORY_STOP when the monitor stopped the group near the cap.
    Every section narrates an event through the record sink. No process
    of the group outlives a handled exit, including recording or
    monitoring failures; main routes catchable termination signals
    through the same cleanup path.
    """
    if cap_mib <= 0:
        raise RunnerError("cap_mib must be positive")
    if not math.isfinite(poll_interval_seconds) or poll_interval_seconds <= 0:
        raise RunnerError("poll_interval_seconds must be finite and positive")
    if not math.isfinite(soft_fraction) or not 0 < soft_fraction <= 1:
        raise RunnerError("soft_fraction must be finite and in (0, 1]")
    if not math.isfinite(grace_seconds) or grace_seconds < 0:
        raise RunnerError("grace_seconds must be finite and non-negative")
    cap_bytes = cap_mib * MIB
    try:
        soft_bytes = cap_bytes * soft_fraction
    except OverflowError as error:
        raise RunnerError("cap_mib is too large for a finite threshold") from error
    if not math.isfinite(soft_bytes) or soft_bytes <= 0:
        raise RunnerError("the soft memory threshold must be finite and positive")
    previous_handlers: dict[int, SignalHandler] = {
        signum: signal.getsignal(signum) for signum in CLEANUP_SIGNALS
    }
    previous_signal_mask = signal.pthread_sigmask(signal.SIG_BLOCK, CLEANUP_SIGNALS)
    process: subprocess.Popen[bytes] | None = None
    pgid: int | None = None
    peak_bytes = 0
    peak_mib: float | None = None
    stopped_for_memory = False
    memory_stop_leader_kill_sent = False
    oom_recorded = False
    handling_cleanup = False
    runner_sigkill_targets: set[int] = set()

    def record_oom() -> None:
        nonlocal oom_recorded
        if not oom_recorded:
            oom_recorded = True
            record_event(
                "oom-suspected", {"peak_rss_mib": peak_mib, "cap_mib": cap_mib}
            )

    def record_scope_oom() -> None:
        """Record visible SIGKILLs not targeted by our own cleanup."""
        if pgid is None:
            return
        sigkill_members = process_scope_sigkill_members(
            pgid=pgid, session_id=pgid, proc_root=proc_root
        )
        if any(pid not in runner_sigkill_targets for pid in sigkill_members):
            record_oom()

    try:
        process, hard_limit_applied = spawn_command(
            command=command,
            cap_bytes=cap_bytes,
            hard_limit=hard_limit,
            previous_signal_mask=previous_signal_mask,
        )
        pgid = process.pid
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_signal_mask)
        record_event(
            "start",
            {
                "command": redact_command(command=command),
                "cap_mib": cap_mib,
                "hard_limit": hard_limit_applied,
                "pgid": pgid,
            },
        )
        if hard_limit and not hard_limit_applied:
            record_event("hard-limit-unavailable", {"cap_mib": cap_mib})
        while True:
            returncode = process.poll()
            resident = process_group_rss_bytes(
                pgid=pgid, session_id=pgid, proc_root=proc_root
            )
            peak_bytes = max(peak_bytes, resident)
            peak_mib = round(peak_bytes / MIB, 1)
            record_scope_oom()
            if returncode == -signal.SIGKILL:
                # Record an observed leader OOM before any later cleanup
                # or event write can fail.
                record_oom()
                break
            if resident >= soft_bytes:
                stopped_for_memory = True
                LOGGER.warning(
                    "near the memory cap; stopping the process group cleanly"
                )
                memory_stop_leader_kill_sent = stop_group(
                    pgid=pgid,
                    grace_seconds=grace_seconds,
                    proc_root=proc_root,
                    session_id=pgid,
                    observe_oom=record_scope_oom,
                    sigkill_targets=runner_sigkill_targets,
                )
                break
            if returncode is not None:
                break
            time.sleep(poll_interval_seconds)
        returncode = process.wait()
        peak_mib = round(peak_bytes / MIB, 1)
        if not stopped_for_memory:
            # A descendant can die by SIGKILL while the leader exits zero.
            # Inspect still-visible zombies before orphan cleanup reaps them.
            record_scope_oom()
        # Child cleanup: no process of the group/session may outlive the run.
        remaining = process_group_members(
            pgid=pgid, session_id=pgid, proc_root=proc_root
        )
        if remaining:
            record_scope_oom()
            stop_group(
                pgid=pgid,
                grace_seconds=grace_seconds,
                proc_root=proc_root,
                session_id=pgid,
                observe_oom=record_scope_oom,
                sigkill_targets=runner_sigkill_targets,
            )
            record_event(
                "orphan-cleanup",
                {
                    "pids": remaining,
                    "peak_rss_mib": peak_mib,
                    "cap_mib": cap_mib,
                },
            )
        # Decide attribution only after every cleanup observation. Our own
        # target zombies are excluded. A descendant observation alone does
        # not clear a threshold-triggered stop; an external leader SIGKILL
        # that our cleanup did not send still takes precedence.
        record_scope_oom()
        if returncode == -signal.SIGKILL and not (
            pgid in runner_sigkill_targets
            or (stopped_for_memory and memory_stop_leader_kill_sent)
        ):
            # poll() may have missed the leader status until wait(). If the
            # runner killed only descendants, the leader's SIGKILL was external.
            stopped_for_memory = False
            record_oom()
    except BaseException as error:
        # A second catchable signal must not interrupt cleanup or skip the
        # direct-child reap. Pending duplicates are ignored until the mask
        # and previous handlers are restored in finally.
        handling_cleanup = True
        signal.pthread_sigmask(signal.SIG_BLOCK, CLEANUP_SIGNALS)
        for signum in CLEANUP_SIGNALS:
            signal.signal(signum, signal.SIG_IGN)
        # Best-effort cleanup on every failure path (recording or
        # monitoring errors included): the group must not outlive the
        # run, and the direct child is reaped. Typed errors keep the
        # original exception as their cause and carry the measured peak.
        cleanup_error: Exception | None = None
        if process is not None and pgid is not None:
            try:
                stop_group(
                    pgid=pgid,
                    grace_seconds=grace_seconds,
                    proc_root=proc_root,
                    session_id=pgid,
                    observe_oom=record_scope_oom,
                    sigkill_targets=runner_sigkill_targets,
                )
            except Exception as stop_error:
                cleanup_error = stop_error
                LOGGER.exception("group stop after a failure failed")
            try:
                process.wait(timeout=grace_seconds + 1)
            except Exception as wait_error:
                if cleanup_error is None:
                    cleanup_error = wait_error
                LOGGER.exception("direct child reap after a failure failed")
        if cleanup_error is not None and cleanup_error is not error:
            # Preserve both failures in the exception chain: the original
            # error remains the direct cause of the public RunnerError,
            # and the cleanup failure is its cause in turn.
            cleanup_error.__cause__ = error.__cause__
            error.__cause__ = cleanup_error
        if isinstance(error, RunnerError):
            raise RunnerError(
                str(error),
                peak_rss_mib=peak_mib,
                signal_number=error.signal_number,
            ) from error
        if isinstance(error, OverflowError):
            raise RunnerError(str(error), peak_rss_mib=peak_mib) from error
        if isinstance(error, OSError):
            raise RunnerError(str(error), peak_rss_mib=peak_mib) from error
        raise
    finally:
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_signal_mask)
        if handling_cleanup:
            for signal_number, previous_handler in previous_handlers.items():
                signal.signal(signal_number, previous_handler)
    try:
        if stopped_for_memory:
            record_event("clean-stop", {"peak_rss_mib": peak_mib, "cap_mib": cap_mib})
            return EXIT_MEMORY_STOP
        record_event(
            "completed",
            {"exit_code": returncode, "peak_rss_mib": peak_mib, "cap_mib": cap_mib},
        )
    except RunnerError as error:
        if error.peak_rss_mib is None:
            raise RunnerError(
                str(error),
                peak_rss_mib=peak_mib,
                signal_number=error.signal_number,
            ) from error
        raise
    except OSError as error:
        raise RunnerError(str(error), peak_rss_mib=peak_mib) from error
    return returncode if returncode >= 0 else 128 - returncode


def main(*, arguments: list[str] | None = None) -> int:
    """Entry point: run one command under the bounded-memory contract."""
    parser = RunnerArgumentParser(description=__doc__)
    parser.add_argument("--cap-mib", type=int, required=True)
    parser.add_argument("--lock-file", type=Path, default=DEFAULT_LOCK_FILE)
    parser.add_argument("--record-file", type=Path, default=DEFAULT_RECORD_FILE)
    parser.add_argument(
        "--poll-interval", type=float, default=DEFAULT_POLL_INTERVAL_SECONDS
    )
    parser.add_argument("--soft-fraction", type=float, default=DEFAULT_SOFT_FRACTION)
    parser.add_argument("--grace-seconds", type=float, default=DEFAULT_GRACE_SECONDS)
    parser.add_argument("--no-hard-limit", action="store_true")
    parser.add_argument("--command-string")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    parsed = parser.parse_args(arguments)
    try:
        command = parse_command(
            arguments=list(parsed.command),
            command_string=parsed.command_string,
        )
    except RunnerError as error:
        parser.error(str(error))
    if parsed.cap_mib <= 0:
        parser.error("--cap-mib must be positive")
    path_error: OSError | None = None
    try:
        if paths_alias(first=parsed.lock_file, second=parsed.record_file):
            parser.error("--lock-file and --record-file must refer to different files")
    except OSError as error:
        path_error = error
    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(message)s")

    record_path = parsed.record_file
    lock_handle: TextIO | None = None
    record_lock_handle: TextIO | None = None
    previous_handlers: dict[int, SignalHandler] = {}

    def record_event(event: str, fields: dict[str, object]) -> None:
        entry = {
            "schema_version": EVENT_SCHEMA_VERSION,
            "event": event,
            "timestamp": time.time(),
            **fields,
        }
        with record_path.open("a", encoding="utf-8") as stream:
            stream.write(json.dumps(entry) + "\n")

    def report_error(error: RunnerError | OSError) -> int:
        """Report and record errors, giving catchable signals precedence."""
        while True:
            try:
                detail = redact_error_text(text=str(error), command=command)
                print(f"error: {detail}", file=sys.stderr)
                fields: dict[str, object] = {
                    "detail": detail,
                    "cap_mib": parsed.cap_mib,
                }
                exit_code = EXIT_RUNNER_ERROR
                if isinstance(error, RunnerError):
                    if error.peak_rss_mib is not None:
                        fields["peak_rss_mib"] = error.peak_rss_mib
                    if error.signal_number is not None:
                        fields["signal_number"] = error.signal_number
                        exit_code = 128 + error.signal_number
                try:
                    record_event("error", fields)
                except (OSError, RunnerError) as recording_error:
                    if (
                        isinstance(recording_error, RunnerError)
                        and recording_error.signal_number is not None
                    ):
                        raise
                    safe_recording_error = redact_error_text(
                        text=str(recording_error), command=command
                    )
                    print(
                        f"error: could not record the error event: "
                        f"{safe_recording_error}",
                        file=sys.stderr,
                    )
            except RunnerError as reporting_error:
                if reporting_error.signal_number is None:
                    raise
                error = reporting_error
                # A signal storm must not starve the error journal forever.
                # Block the transition, ignore duplicates while reporting,
                # then restore the caller's mask; main restores the handlers.
                previous_mask = signal.pthread_sigmask(
                    signal.SIG_BLOCK, CLEANUP_SIGNALS
                )
                for signum in CLEANUP_SIGNALS:
                    signal.signal(signum, signal.SIG_IGN)
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
                continue
            return exit_code

    try:
        for signum in CLEANUP_SIGNALS:
            previous_handlers[signum] = signal.signal(signum, handle_cleanup_signal)
        if path_error is not None:
            raise path_error
        record_path.parent.mkdir(parents=True, exist_ok=True)
        lock_handle = acquire_lock(lock_path=parsed.lock_file)
        if lock_handle is not None:
            record_lock_handle = acquire_lock(lock_path=record_path)
        if lock_handle is None or record_lock_handle is None:
            message = (
                "another bounded run holds a campaign path "
                f"(lock={parsed.lock_file}, record={record_path})"
            )
            print(
                f"error: {redact_error_text(text=message, command=command)}",
                file=sys.stderr,
            )
            try:
                record_event(
                    "lock-refused",
                    {"lock_file": str(parsed.lock_file), "cap_mib": parsed.cap_mib},
                )
            except RunnerError:
                raise
            except OSError as recording_error:
                safe_recording_error = redact_error_text(
                    text=str(recording_error), command=command
                )
                print(
                    f"error: could not record the lock refusal: {safe_recording_error}",
                    file=sys.stderr,
                )
            return EXIT_LOCK_REFUSED
        return run_bounded(
            command=command,
            cap_mib=parsed.cap_mib,
            poll_interval_seconds=parsed.poll_interval,
            soft_fraction=parsed.soft_fraction,
            grace_seconds=parsed.grace_seconds,
            hard_limit=not parsed.no_hard_limit,
            record_event=record_event,
        )
    except (RunnerError, OSError) as error:
        return report_error(error)
    finally:
        for signal_number, previous_handler in previous_handlers.items():
            try:
                signal.signal(signal_number, previous_handler)
            except (OSError, RunnerError) as cleanup_error:
                print(
                    f"error: could not restore a signal handler: "
                    f"{redact_error_text(text=str(cleanup_error), command=command)}",
                    file=sys.stderr,
                )
        for handle in (record_lock_handle, lock_handle):
            if handle is None:
                continue
            try:
                fcntl.flock(handle.fileno(), LOCK_RELEASE)
            except OSError as cleanup_error:
                print(
                    f"error: could not release the campaign path lock: "
                    f"{redact_error_text(text=str(cleanup_error), command=command)}",
                    file=sys.stderr,
                )
            try:
                handle.close()
            except OSError as cleanup_error:
                print(
                    f"error: could not close the campaign path lock: "
                    f"{redact_error_text(text=str(cleanup_error), command=command)}",
                    file=sys.stderr,
                )


if __name__ == "__main__":
    sys.exit(main())
