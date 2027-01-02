"""Tests of the bounded-memory runner (stdlib unittest).

The memory hog fixtures are small Python one-liners: one allocates
unboundedly until the monitor stops the group (with a `sleep` grandchild
to prove no orphan survives), one allocates a fixed block that the
RLIMIT_AS hard limit refuses. Every case runs in a temporary directory
with its own lock and record files.
"""

from __future__ import annotations

import io
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from collections.abc import Callable
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.memory_runner import (
    CLEANUP_SIGNALS,
    DEFAULT_LOCK_FILE,
    EVENT_SCHEMA_VERSION,
    EXIT_LOCK_REFUSED,
    EXIT_MEMORY_STOP,
    EXIT_RUNNER_ERROR,
    MIB,
    RunnerArgumentParser,
    RunnerError,
    acquire_lock,
    default_cache_home,
    handle_cleanup_signal,
    main,
    parse_command,
    process_group_members,
    process_group_rss_bytes,
    process_rss_bytes,
    process_wait_exit_code,
    read_events,
    redact_argument_text,
    redact_command,
    redact_error_text,
    run_bounded,
    spawn_command,
    stop_group,
)

HOG_WITH_GRANDCHILD = (
    "import subprocess, time\n"
    "subprocess.Popen(['sleep', '60'])\n"
    "block = bytearray(4 * 1024 * 1024)\n"
    "while True:\n"
    "    block.extend(bytearray(4 * 1024 * 1024))\n"
    "    time.sleep(0.05)\n"
)
FIXED_ALLOCATION = "bytearray(512 * 1024 * 1024)\n"
PARENT_EXITS_WITH_HOG = (
    "import subprocess, sys\n"
    "subprocess.Popen([sys.executable, '-c', "
    "'import time; block = bytearray(48 * 1024 * 1024); time.sleep(30)'])\n"
)
PARENT_EXITS_WITH_SLEEP = "import subprocess\nsubprocess.Popen(['sleep', '30'])\n"
DESCENDANT_SIGKILL_THEN_LEADER_EXIT = (
    "import pathlib, subprocess, sys, time\n"
    "child = subprocess.Popen([sys.executable, '-c', "
    "'import os, signal; os.kill(os.getpid(), signal.SIGKILL)'])\n"
    "stat = pathlib.Path(f'/proc/{child.pid}/stat')\n"
    "deadline = time.monotonic() + 5\n"
    "while time.monotonic() < deadline:\n"
    "    raw = stat.read_text() if stat.exists() else ''\n"
    "    fields = raw[raw.rfind(')') + 1:].split()\n"
    "    if fields and fields[0] == 'Z':\n"
    "        break\n"
    "    time.sleep(0.01)\n"
    "time.sleep(1)\n"
)
SIGNAL_WORKLOAD = (
    "import subprocess, time\nsubprocess.Popen(['sleep', '60'])\ntime.sleep(30)\n"
)
GROUP_CLEANUP_TIMEOUT_SECONDS = 5.0


def regrouped_child_workload(*, root: Path) -> str:
    """Build a parent that exits after its child moves to a new group."""
    pid_file = root / "child.pid"
    ready_file = root / "child.ready"
    child_code = (
        "import os, pathlib, time; "
        "os.setpgid(0, 0); "
        f"pathlib.Path({str(ready_file)!r}).write_text('ready'); "
        "time.sleep(30)"
    )
    return (
        "import pathlib, subprocess, sys, time\n"
        f"child = subprocess.Popen([sys.executable, '-c', {child_code!r}])\n"
        f"pathlib.Path({str(pid_file)!r}).write_text(str(child.pid))\n"
        "deadline = time.monotonic() + 5\n"
        f"ready = pathlib.Path({str(ready_file)!r})\n"
        "while not ready.exists() and time.monotonic() < deadline:\n"
        "    time.sleep(0.01)\n"
    )


def regrouped_memory_hog_workload(*, root: Path) -> str:
    """Build a regrouped child whose RSS must trigger the session monitor."""
    pid_file = root / "memory-child.pid"
    ready_file = root / "memory-child.ready"
    child_code = (
        "import os, pathlib, time; "
        "os.setpgid(0, 0); "
        f"pathlib.Path({str(ready_file)!r}).write_text('ready'); "
        "block = bytearray(48 * 1024 * 1024); "
        "time.sleep(30)"
    )
    return (
        "import pathlib, subprocess, sys, time\n"
        f"child = subprocess.Popen([sys.executable, '-c', {child_code!r}])\n"
        f"pathlib.Path({str(pid_file)!r}).write_text(str(child.pid))\n"
        "deadline = time.monotonic() + 5\n"
        f"ready = pathlib.Path({str(ready_file)!r})\n"
        "while not ready.exists() and time.monotonic() < deadline:\n"
        "    time.sleep(0.01)\n"
        "time.sleep(30)\n"
    )


def integer_field(*, fields: dict[str, object], name: str) -> int:
    """Read an integer event field, rejecting booleans and other types."""
    value = fields[name]
    if type(value) is not int:
        raise AssertionError(f"event field {name} is not an integer: {value!r}")
    return value


class EventCapture:
    """An event sink that keeps every (event, fields) pair in memory."""

    def __init__(self) -> None:
        self.events: list[tuple[str, dict[str, object]]] = []

    def record(self, event: str, fields: dict[str, object]) -> None:
        self.events.append((event, fields))

    def names(self) -> list[str]:
        return [event for event, _ in self.events]

    def fields_of(self, event: str) -> dict[str, object]:
        for name, fields in self.events:
            if name == event:
                return fields
        raise AssertionError(f"event {event} not recorded")

    def int_field(self, event: str, name: str) -> int:
        return integer_field(fields=self.fields_of(event), name=name)

    def count(self, event: str) -> int:
        return sum(name == event for name, _ in self.events)


def group_is_empty_eventually(*, pgid: int) -> bool:
    """Return whether every group member disappears before the deadline."""
    deadline = time.monotonic() + GROUP_CLEANUP_TIMEOUT_SECONDS
    while time.monotonic() < deadline:
        if not process_group_members(pgid=pgid):
            return True
        time.sleep(0.05)
    return not process_group_members(pgid=pgid)


class ProcessGroupScanTest(unittest.TestCase):
    """The /proc scanning sees a real process group and its memory."""

    def test_scans_members_and_rss_of_a_live_group(self) -> None:
        process = subprocess.Popen(["sleep", "30"], start_new_session=True)
        self.addCleanup(process.kill)
        try:
            members = process_group_members(pgid=process.pid)
            self.assertIn(process.pid, members)
            self.assertGreater(process_group_rss_bytes(pgid=process.pid), 0)
        finally:
            process.kill()
            process.wait()
        self.assertEqual(process_group_members(pgid=process.pid), [])

    def test_reads_a_visible_zombie_sigkill_wait_status(self) -> None:
        child = subprocess.Popen(
            [
                sys.executable,
                "-c",
                "import os, signal; os.kill(os.getpid(), signal.SIGKILL)",
            ]
        )
        try:
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                if process_wait_exit_code(pid=child.pid) is not None:
                    break
                time.sleep(0.01)
            self.assertEqual(process_wait_exit_code(pid=child.pid), -signal.SIGKILL)
        finally:
            child.wait()

    def test_proc_permission_errors_propagate(self) -> None:
        with mock.patch(
            "pathlib.Path.read_text", side_effect=PermissionError("denied")
        ):
            with self.assertRaises(PermissionError):
                process_rss_bytes(pid=123)
            with self.assertRaises(PermissionError):
                process_group_members(pgid=123)


class RunBoundedTest(unittest.TestCase):
    """The monitoring loop: completion, hard limit, clean stop, orphans."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.capture = EventCapture()

    def assert_group_empty(self, *, pgid: int) -> None:
        """Poll until the init process reaps the whole workload session."""
        deadline = time.monotonic() + GROUP_CLEANUP_TIMEOUT_SECONDS
        while time.monotonic() < deadline:
            if not process_group_members(pgid=pgid, session_id=pgid):
                return
            time.sleep(0.05)
        self.assertEqual(process_group_members(pgid=pgid, session_id=pgid), [])

    def test_returns_the_command_exit_code_when_it_completes(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", "pass"],
            cap_mib=256,
            record_event=self.capture.record,
        )
        self.assertEqual(exit_code, 0)
        self.assertEqual(self.capture.names(), ["start", "completed"])
        self.assertEqual(self.capture.fields_of("completed")["exit_code"], 0)
        self.assertTrue(self.capture.fields_of("start")["hard_limit"])

    def test_tiny_positive_soft_fraction_does_not_stop_at_zero_rss(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = 0
        process.wait.return_value = 0
        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch("tools.memory_runner.process_group_rss_bytes", return_value=0),
            mock.patch("tools.memory_runner.process_group_members", return_value=[]),
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=256,
                soft_fraction=1e-300,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, 0)
        self.assertEqual(self.capture.names(), ["start", "completed"])

    def test_hard_limit_refusal_is_not_mislabeled_as_an_observed_oom(self) -> None:
        with mock.patch("tools.memory_runner.process_group_rss_bytes", return_value=0):
            exit_code = run_bounded(
                command=[sys.executable, "-c", FIXED_ALLOCATION],
                cap_mib=256,
                record_event=self.capture.record,
            )
        self.assertNotEqual(exit_code, 0)
        self.assertEqual(self.capture.names(), ["start", "completed"])
        self.assertNotEqual(self.capture.fields_of("completed")["exit_code"], 0)
        # RLIMIT_AS refusal is an ordinary child exit to the parent, not an
        # observable OOM kill. The nonzero completed event is the honest record.
        self.assertNotIn("oom-suspected", self.capture.names())

    def test_same_allocation_succeeds_without_the_hard_limit(self) -> None:
        # Same cap and allocation as the refusal arm; only hard_limit changes.
        # RSS monitoring is disabled in both arms so it cannot confound the contrast.
        with mock.patch("tools.memory_runner.process_group_rss_bytes", return_value=0):
            exit_code = run_bounded(
                command=[sys.executable, "-c", FIXED_ALLOCATION],
                cap_mib=256,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, 0)
        self.assertNotIn("hard-limit-unavailable", self.capture.names())

    def test_clean_stop_near_the_cap_leaves_no_orphan_process(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", HOG_WITH_GRANDCHILD],
            cap_mib=64,
            soft_fraction=0.5,
            poll_interval_seconds=0.05,
            grace_seconds=2.0,
            hard_limit=False,
            record_event=self.capture.record,
        )
        self.assertEqual(exit_code, EXIT_MEMORY_STOP)
        self.assertIn("clean-stop", self.capture.names())
        pgid = self.capture.int_field("start", "pgid")
        self.assert_group_empty(pgid=pgid)

    def test_memory_threshold_precedes_the_group_leader_exit(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", PARENT_EXITS_WITH_HOG],
            cap_mib=64,
            soft_fraction=0.5,
            poll_interval_seconds=0.5,
            grace_seconds=2.0,
            hard_limit=False,
            record_event=self.capture.record,
        )
        self.assertEqual(exit_code, EXIT_MEMORY_STOP)
        self.assertIn("clean-stop", self.capture.names())
        pgid = self.capture.int_field("start", "pgid")
        self.assert_group_empty(pgid=pgid)

    def test_descendant_sigkill_is_recorded_once_when_leader_exits_zero(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", DESCENDANT_SIGKILL_THEN_LEADER_EXIT],
            cap_mib=256,
            poll_interval_seconds=0.02,
            grace_seconds=0.2,
            hard_limit=False,
            record_event=self.capture.record,
        )
        self.assertEqual(exit_code, 0)
        self.assertEqual(self.capture.count("oom-suspected"), 1)
        self.assertEqual(self.capture.fields_of("completed")["exit_code"], 0)
        pgid = self.capture.int_field("start", "pgid")
        self.assert_group_empty(pgid=pgid)

    def test_setpgid_descendant_is_cleaned_after_the_leader_exits(self) -> None:
        workload = regrouped_child_workload(root=self.root)
        pgid: int | None = None
        child_pid: int | None = None
        try:
            exit_code = run_bounded(
                command=[sys.executable, "-c", workload],
                cap_mib=256,
                poll_interval_seconds=0.02,
                grace_seconds=0.2,
                hard_limit=False,
                record_event=self.capture.record,
            )
            self.assertEqual(exit_code, 0)
            pgid = self.capture.int_field("start", "pgid")
            child_pid = int((self.root / "child.pid").read_text(encoding="utf-8"))
            cleanup = self.capture.fields_of("orphan-cleanup")
            pids = cleanup["pids"]
            assert isinstance(pids, list)
            self.assertIn(child_pid, pids)
            self.assert_group_empty(pgid=pgid)
        finally:
            if (
                pgid is not None
                and child_pid is not None
                and child_pid in process_group_members(pgid=pgid, session_id=pgid)
            ):
                os.kill(child_pid, signal.SIGKILL)

    def test_setpgid_descendant_rss_triggers_session_memory_stop(self) -> None:
        workload = regrouped_memory_hog_workload(root=self.root)
        pgid: int | None = None
        try:
            exit_code = run_bounded(
                command=[sys.executable, "-c", workload],
                cap_mib=64,
                soft_fraction=0.5,
                poll_interval_seconds=0.02,
                grace_seconds=0.2,
                hard_limit=False,
                record_event=self.capture.record,
            )
            self.assertEqual(exit_code, EXIT_MEMORY_STOP)
            self.assertIn("clean-stop", self.capture.names())
            pgid = self.capture.int_field("start", "pgid")
            self.assert_group_empty(pgid=pgid)
        finally:
            if pgid is not None:
                for pid in process_group_members(pgid=pgid, session_id=pgid):
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass

    def test_observed_leader_sigkill_records_oom_before_memory_threshold(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = -signal.SIGKILL
        process.wait.return_value = -signal.SIGKILL
        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch(
                "tools.memory_runner.process_group_rss_bytes", return_value=64 * MIB
            ),
            mock.patch("tools.memory_runner.process_group_members", return_value=[]),
            mock.patch("tools.memory_runner.stop_group") as stop,
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=64,
                soft_fraction=0.5,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, 128 + signal.SIGKILL)
        self.assertEqual(self.capture.count("oom-suspected"), 1)
        self.assertNotIn("clean-stop", self.capture.names())
        stop.assert_not_called()

    def test_wait_observed_sigkill_records_oom_after_a_threshold_poll(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = None
        process.wait.return_value = -signal.SIGKILL
        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch(
                "tools.memory_runner.process_group_rss_bytes", return_value=64 * MIB
            ),
            mock.patch("tools.memory_runner.process_group_members", return_value=[]),
            mock.patch("tools.memory_runner.stop_group", return_value=False) as stop,
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=64,
                soft_fraction=0.5,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, 128 + signal.SIGKILL)
        self.assertEqual(self.capture.count("oom-suspected"), 1)
        self.assertIn("completed", self.capture.names())
        self.assertNotIn("clean-stop", self.capture.names())
        stop.assert_called_once()

    def test_runner_leader_sigkill_during_memory_stop_is_not_external_oom(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = None
        process.wait.return_value = -signal.SIGKILL
        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch(
                "tools.memory_runner.process_group_rss_bytes", return_value=64 * MIB
            ),
            mock.patch("tools.memory_runner.process_group_members", return_value=[]),
            mock.patch("tools.memory_runner.stop_group", return_value=True),
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=64,
                soft_fraction=0.5,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, EXIT_MEMORY_STOP)
        self.assertEqual(self.capture.count("oom-suspected"), 0)
        self.assertIn("clean-stop", self.capture.names())

    def test_oom_observed_during_memory_stop_preserves_stop_attribution(
        self,
    ) -> None:
        for leader_kill_sent, wait_status in ((False, 0), (True, -signal.SIGKILL)):
            with self.subTest(leader_kill_sent=leader_kill_sent):
                capture = EventCapture()
                process = mock.Mock()
                process.pid = 4242
                process.poll.return_value = None
                process.wait.return_value = wait_status

                def observing_stop(
                    _leader_kill_sent: bool = leader_kill_sent, **kwargs: object
                ) -> bool:
                    observer = kwargs["observe_oom"]
                    assert callable(observer)
                    observer()
                    return _leader_kill_sent

                with (
                    mock.patch(
                        "tools.memory_runner.spawn_command",
                        return_value=(process, False),
                    ),
                    mock.patch(
                        "tools.memory_runner.process_group_rss_bytes",
                        return_value=64 * MIB,
                    ),
                    mock.patch(
                        "tools.memory_runner.process_group_members", return_value=[]
                    ),
                    mock.patch(
                        "tools.memory_runner.process_scope_sigkill_members",
                        side_effect=[[], [4343], [4343]],
                    ),
                    mock.patch(
                        "tools.memory_runner.stop_group", side_effect=observing_stop
                    ),
                ):
                    exit_code = run_bounded(
                        command=["fixture"],
                        cap_mib=64,
                        soft_fraction=0.5,
                        hard_limit=False,
                        record_event=capture.record,
                    )
                self.assertEqual(exit_code, EXIT_MEMORY_STOP)
                self.assertEqual(capture.count("oom-suspected"), 1)
                self.assertIn("clean-stop", capture.names())
                self.assertNotIn("completed", capture.names())

    def test_own_orphan_cleanup_sigkill_is_not_an_external_oom(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = None
        process.wait.return_value = -signal.SIGKILL

        def cleanup_stop(**kwargs: object) -> bool:
            targets = kwargs["sigkill_targets"]
            assert isinstance(targets, set)
            if not targets:
                targets.update({4242, 4343})
                return True
            observer = kwargs["observe_oom"]
            assert callable(observer)
            observer()
            return False

        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch(
                "tools.memory_runner.process_group_rss_bytes", return_value=64 * MIB
            ),
            mock.patch(
                "tools.memory_runner.process_group_members", return_value=[4343]
            ),
            mock.patch(
                "tools.memory_runner.process_scope_sigkill_members",
                side_effect=[[], [4343], [4343], [4343]],
            ),
            mock.patch("tools.memory_runner.stop_group", side_effect=cleanup_stop),
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=64,
                soft_fraction=0.5,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, EXIT_MEMORY_STOP)
        self.assertEqual(self.capture.count("oom-suspected"), 0)
        self.assertIn("clean-stop", self.capture.names())

    def test_late_external_oom_during_orphan_cleanup_preserves_memory_stop(
        self,
    ) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = None
        process.wait.return_value = -signal.SIGKILL

        def cleanup_stop(**kwargs: object) -> bool:
            targets = kwargs["sigkill_targets"]
            assert isinstance(targets, set)
            if not targets:
                targets.update({4242, 4343})
                return True
            observer = kwargs["observe_oom"]
            assert callable(observer)
            observer()
            return False

        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch(
                "tools.memory_runner.process_group_rss_bytes", return_value=64 * MIB
            ),
            mock.patch(
                "tools.memory_runner.process_group_members", return_value=[4343]
            ),
            mock.patch(
                "tools.memory_runner.process_scope_sigkill_members",
                side_effect=[[], [], [4444], [4444]],
            ),
            mock.patch("tools.memory_runner.stop_group", side_effect=cleanup_stop),
        ):
            exit_code = run_bounded(
                command=["fixture"],
                cap_mib=64,
                soft_fraction=0.5,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(exit_code, EXIT_MEMORY_STOP)
        self.assertEqual(self.capture.count("oom-suspected"), 1)
        self.assertIn("clean-stop", self.capture.names())
        self.assertNotIn("completed", self.capture.names())
        names = self.capture.names()
        self.assertLess(names.index("oom-suspected"), names.index("orphan-cleanup"))
        self.assertLess(names.index("orphan-cleanup"), names.index("clean-stop"))

    def test_oom_event_precedes_orphan_cleanup_failure(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = -signal.SIGKILL
        process.wait.return_value = -signal.SIGKILL
        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch("tools.memory_runner.process_group_rss_bytes", return_value=0),
            mock.patch(
                "tools.memory_runner.process_group_members", return_value=[4343]
            ),
            mock.patch(
                "tools.memory_runner.stop_group",
                side_effect=RunnerError("cleanup failed"),
            ),
            self.assertRaises(RunnerError),
        ):
            run_bounded(
                command=["fixture"],
                cap_mib=64,
                hard_limit=False,
                record_event=self.capture.record,
            )
        self.assertEqual(self.capture.names()[:2], ["start", "oom-suspected"])
        self.assertEqual(self.capture.count("oom-suspected"), 1)

    def test_oom_event_precedes_completed_write_failure(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = -signal.SIGKILL
        process.wait.return_value = -signal.SIGKILL

        def failing_sink(event: str, fields: dict[str, object]) -> None:
            self.capture.record(event, fields)
            if event == "completed":
                raise OSError("completed write failed")

        with (
            mock.patch(
                "tools.memory_runner.spawn_command", return_value=(process, False)
            ),
            mock.patch("tools.memory_runner.process_group_rss_bytes", return_value=0),
            mock.patch("tools.memory_runner.process_group_members", return_value=[]),
            mock.patch("tools.memory_runner.stop_group", return_value=False),
            self.assertRaises(RunnerError),
        ):
            run_bounded(
                command=["fixture"],
                cap_mib=64,
                hard_limit=False,
                record_event=failing_sink,
            )
        self.assertEqual(self.capture.names()[:2], ["start", "oom-suspected"])
        self.assertEqual(self.capture.count("oom-suspected"), 1)

    def test_oom_event_is_not_duplicated_when_its_sink_is_interrupted(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.poll.return_value = -signal.SIGKILL
        process.wait.return_value = -signal.SIGKILL
        previous_handler = signal.signal(signal.SIGTERM, handle_cleanup_signal)

        def signaling_sink(event: str, fields: dict[str, object]) -> None:
            self.capture.record(event, fields)
            if event == "oom-suspected":
                os.kill(os.getpid(), signal.SIGTERM)

        def observing_stop(**kwargs: object) -> bool:
            observer = kwargs["observe_oom"]
            assert callable(observer)
            observer()
            return False

        try:
            with (
                mock.patch(
                    "tools.memory_runner.spawn_command", return_value=(process, False)
                ),
                mock.patch(
                    "tools.memory_runner.process_group_rss_bytes", return_value=0
                ),
                mock.patch(
                    "tools.memory_runner.process_group_members", return_value=[]
                ),
                mock.patch(
                    "tools.memory_runner.process_scope_sigkill_members",
                    side_effect=[[4242], [4242]],
                ),
                mock.patch(
                    "tools.memory_runner.stop_group", side_effect=observing_stop
                ),
                self.assertRaises(RunnerError),
            ):
                run_bounded(
                    command=["fixture"],
                    cap_mib=64,
                    hard_limit=False,
                    record_event=signaling_sink,
                )
        finally:
            signal.signal(signal.SIGTERM, previous_handler)
        self.assertEqual(self.capture.count("oom-suspected"), 1)

    def test_orphan_cleanup_event_carries_the_measured_peak(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", PARENT_EXITS_WITH_SLEEP],
            cap_mib=256,
            poll_interval_seconds=0.2,
            grace_seconds=2.0,
            hard_limit=False,
            record_event=self.capture.record,
        )
        self.assertEqual(exit_code, 0)
        self.assertIn("orphan-cleanup", self.capture.names())
        cleanup = self.capture.fields_of("orphan-cleanup")
        peak = cleanup["peak_rss_mib"]
        assert isinstance(peak, float)
        self.assertGreaterEqual(peak, 0.0)
        pgid = self.capture.int_field("start", "pgid")
        self.assert_group_empty(pgid=pgid)


class StopGroupTest(unittest.TestCase):
    """Cleanup distinguishes an external leader death from its own kill."""

    def test_descendant_only_sigkill_does_not_claim_the_leader_was_killed(self) -> None:
        with (
            mock.patch("tools.memory_runner.process_is_active", return_value=False),
            mock.patch(
                "tools.memory_runner.process_group_active_members", return_value=[]
            ),
            mock.patch("tools.memory_runner.signal_group") as signal_scope,
        ):
            leader_kill_sent = stop_group(pgid=4242, grace_seconds=0, session_id=4242)
        self.assertFalse(leader_kill_sent)
        self.assertEqual(signal_scope.call_count, 2)
        self.assertEqual(signal_scope.call_args_list[0].kwargs["sig"], signal.SIGTERM)
        self.assertEqual(signal_scope.call_args_list[1].kwargs["sig"], signal.SIGKILL)

    def test_sigkill_targets_are_recorded_before_the_runner_signal(self) -> None:
        targets: set[int] = set()
        with (
            mock.patch("tools.memory_runner.process_is_active", return_value=True),
            mock.patch(
                "tools.memory_runner.process_group_active_members", return_value=[]
            ),
            mock.patch(
                "tools.memory_runner.process_group_members", return_value=[4242, 4343]
            ),
            mock.patch("tools.memory_runner.signal_group") as signal_scope,
        ):
            leader_kill_sent = stop_group(
                pgid=4242,
                grace_seconds=0,
                session_id=4242,
                sigkill_targets=targets,
            )
        self.assertTrue(leader_kill_sent)
        self.assertEqual(targets, {4242, 4343})
        self.assertEqual(signal_scope.call_args_list[-1].kwargs["sig"], signal.SIGKILL)


class SpawnSignalMaskTest(unittest.TestCase):
    """The exec'd workload receives the parent's original signal mask."""

    def test_sigterm_runs_the_child_handler_instead_of_sigkill(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            workload = (
                "import os, pathlib, signal, time\n"
                f"root = pathlib.Path({str(root)!r})\n"
                "def terminate(signum, frame):\n"
                "    (root / 'terminated').write_text('yes')\n"
                "    os._exit(0)\n"
                "signal.signal(signal.SIGTERM, terminate)\n"
                "(root / 'ready').write_text('yes')\n"
                "time.sleep(30)\n"
            )
            previous_mask = signal.pthread_sigmask(signal.SIG_BLOCK, CLEANUP_SIGNALS)
            process: subprocess.Popen[bytes] | None = None
            try:
                process, _ = spawn_command(
                    command=[sys.executable, "-c", workload],
                    cap_bytes=256 * MIB,
                    hard_limit=False,
                    previous_signal_mask=previous_mask,
                )
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
                deadline = time.monotonic() + 5.0
                while not (root / "ready").exists() and time.monotonic() < deadline:
                    time.sleep(0.05)
                self.assertTrue((root / "ready").exists())
                stop_group(pgid=process.pid, grace_seconds=0.2)
                self.assertEqual(process.wait(timeout=5), 0)
                self.assertTrue((root / "terminated").exists())
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
                if process is not None and process.poll() is None:
                    try:
                        os.killpg(process.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    process.wait()


class SpawnErrorTest(unittest.TestCase):
    """Spawn failures stay typed and preserve their original cause."""

    def test_subprocess_error_without_hard_limit_becomes_runner_error(self) -> None:
        spawn_error = subprocess.SubprocessError("spawn failed")
        with (
            mock.patch("tools.memory_runner.subprocess.Popen", side_effect=spawn_error),
            self.assertRaises(RunnerError) as context,
        ):
            spawn_command(
                command=["fixture"],
                cap_bytes=256 * MIB,
                hard_limit=False,
                previous_signal_mask=signal.pthread_sigmask(signal.SIG_BLOCK, []),
            )
        self.assertIs(context.exception.__cause__, spawn_error)

    def test_subprocess_error_during_hard_limit_retry_becomes_runner_error(
        self,
    ) -> None:
        retry_error = subprocess.SubprocessError("retry spawn failed")
        with (
            mock.patch(
                "tools.memory_runner.subprocess.Popen",
                side_effect=[subprocess.SubprocessError("limit refused"), retry_error],
            ),
            self.assertRaises(RunnerError) as context,
        ):
            spawn_command(
                command=["fixture"],
                cap_bytes=256 * MIB,
                hard_limit=True,
                previous_signal_mask=signal.pthread_sigmask(signal.SIG_BLOCK, []),
            )
        self.assertIs(context.exception.__cause__, retry_error)


class MainTest(unittest.TestCase):
    """The entry point: campaign lock refusal and the event record file."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.lock_file = self.root / "campaign.lock"
        self.record_file = self.root / "events.jsonl"

    def arguments(self, *, command: list[str]) -> list[str]:
        return [
            "--cap-mib",
            "256",
            "--lock-file",
            str(self.lock_file),
            "--record-file",
            str(self.record_file),
            "--",
            *command,
        ]

    def test_refuses_a_second_run_while_the_lock_is_held(self) -> None:
        handle = acquire_lock(lock_path=self.lock_file)
        assert handle is not None
        try:
            exit_code = main(
                arguments=self.arguments(command=[sys.executable, "-c", "pass"])
            )
        finally:
            handle.close()
        self.assertEqual(exit_code, EXIT_LOCK_REFUSED)
        recorded = [
            json.loads(line)
            for line in self.record_file.read_text(encoding="utf-8").splitlines()
        ]
        self.assertEqual([entry["event"] for entry in recorded], ["lock-refused"])

    def test_lock_and_record_aliases_are_refused_without_truncation(self) -> None:
        for alias in ("same", "hardlink"):
            with self.subTest(alias=alias):
                journal = self.root / f"{alias}.journal"
                journal.write_text("start\n", encoding="utf-8")
                lock = journal if alias == "same" else self.root / "hardlink.lock"
                if alias == "hardlink":
                    os.link(journal, lock)
                with (
                    mock.patch("sys.stderr", new_callable=io.StringIO),
                    self.assertRaises(SystemExit) as context,
                ):
                    main(
                        arguments=[
                            "--cap-mib",
                            "256",
                            "--lock-file",
                            str(lock),
                            "--record-file",
                            str(journal),
                            "--",
                            sys.executable,
                            "-c",
                            "pass",
                        ]
                    )
                self.assertEqual(context.exception.code, EXIT_RUNNER_ERROR)
                self.assertEqual(journal.read_text(encoding="utf-8"), "start\n")

    def test_path_alias_permission_error_is_typed_and_journaled(self) -> None:
        with (
            mock.patch(
                "tools.memory_runner.os.path.samefile",
                side_effect=PermissionError("search permission denied"),
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
        ):
            exit_code = main(
                arguments=self.arguments(command=[sys.executable, "-c", "pass"])
            )
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertNotIn("Traceback", stderr.getvalue())
        events = read_events(path=self.record_file)
        self.assertEqual([event["event"] for event in events], ["error"])
        self.assertIn("search permission denied", str(events[0]["detail"]))

    def test_runs_the_command_and_records_the_events(self) -> None:
        exit_code = main(
            arguments=self.arguments(command=[sys.executable, "-c", "pass"])
        )
        self.assertEqual(exit_code, 0)
        recorded = [
            json.loads(line)
            for line in self.record_file.read_text(encoding="utf-8").splitlines()
        ]
        self.assertEqual([entry["event"] for entry in recorded], ["start", "completed"])

    def test_huge_cap_is_a_typed_runner_error_with_an_error_event(self) -> None:
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[1] = str(10**400)
        exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        events = read_events(path=self.record_file)
        self.assertEqual([event["event"] for event in events], ["error"])
        self.assertIn("finite threshold", str(events[0]["detail"]))

    def test_spawn_error_redacts_url_credentials_in_stderr_and_record(self) -> None:
        secret_url = "https://user:DUMMY_SECRET@example.invalid/repo?token=DUMMY_SECRET"
        arguments = self.arguments(command=[secret_url])
        with mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertNotIn("DUMMY_SECRET", stderr.getvalue())
        self.assertNotIn("DUMMY_SECRET", self.record_file.read_text(encoding="utf-8"))

    def test_argument_parser_error_redacts_sensitive_options(self) -> None:
        with (
            mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
            self.assertRaises(SystemExit) as context,
        ):
            main(arguments=["--cap-mib", "256", "--api-key=DUMMY_SECRET"])
        self.assertEqual(context.exception.code, EXIT_RUNNER_ERROR)
        self.assertNotIn("DUMMY_SECRET", stderr.getvalue())
        self.assertIn("<redacted>", stderr.getvalue())

    def test_argument_parser_error_masks_ambiguous_sensitive_text(self) -> None:
        parser = RunnerArgumentParser()
        with (
            mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
            self.assertRaises(SystemExit) as context,
        ):
            parser.error("unrecognized arguments: --api-key=x DUMMY_SECRET")
        self.assertEqual(context.exception.code, EXIT_RUNNER_ERROR)
        self.assertNotIn("DUMMY_SECRET", stderr.getvalue())
        self.assertIn("<redacted>", stderr.getvalue())

    def test_spawn_error_redacts_a_sensitive_positional_argument(self) -> None:
        arguments = self.arguments(command=["--api-key=DUMMY_SECRET"])
        with mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertNotIn("DUMMY_SECRET", stderr.getvalue())
        self.assertIn("<redacted>", stderr.getvalue())
        recorded = self.record_file.read_text(encoding="utf-8")
        self.assertNotIn("DUMMY_SECRET", recorded)
        self.assertIn("<redacted>", recorded)

    def test_spawn_error_redacts_escaped_control_characters(self) -> None:
        arguments = self.arguments(command=["--api-key=DUMMY_SECRET\nTOKEN"])
        with mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertNotIn("DUMMY_SECRET", stderr.getvalue())
        self.assertNotIn("TOKEN", stderr.getvalue())
        recorded = self.record_file.read_text(encoding="utf-8")
        self.assertNotIn("DUMMY_SECRET", recorded)
        self.assertNotIn("TOKEN", recorded)
        self.assertIn("<redacted>", recorded)

    def test_subprocess_error_is_a_typed_main_error(self) -> None:
        arguments = self.arguments(command=["fixture"])
        arguments[6:6] = ["--no-hard-limit"]
        with (
            mock.patch(
                "tools.memory_runner.subprocess.Popen",
                side_effect=subprocess.SubprocessError("spawn failed"),
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
        ):
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertNotIn("Traceback", stderr.getvalue())
        events = read_events(path=self.record_file)
        self.assertEqual([event["event"] for event in events], ["error"])
        self.assertIn("spawn failed", str(events[0]["detail"]))

    def test_lock_refusal_survives_an_unwritable_record_file(self) -> None:
        handle = acquire_lock(lock_path=self.lock_file)
        assert handle is not None
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[5] = str(self.root)
        try:
            with mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
                exit_code = main(arguments=arguments)
        finally:
            handle.close()
        self.assertEqual(exit_code, EXIT_LOCK_REFUSED)
        self.assertIn("could not record the lock refusal", stderr.getvalue())
        self.assertNotIn("Traceback", stderr.getvalue())

    def test_signal_during_lock_refusal_record_preserves_signal_exit(self) -> None:
        handle = acquire_lock(lock_path=self.lock_file)
        assert handle is not None
        real_dumps = json.dumps

        def signaling_dumps(entry: dict[str, object]) -> str:
            if entry.get("event") == "lock-refused":
                os.kill(os.getpid(), signal.SIGTERM)
            return real_dumps(entry)

        try:
            with (
                mock.patch(
                    "tools.memory_runner.json.dumps", side_effect=signaling_dumps
                ),
                mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
            ):
                exit_code = main(
                    arguments=self.arguments(command=[sys.executable, "-c", "pass"])
                )
        finally:
            handle.close()
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        self.assertNotIn("could not record the lock refusal", stderr.getvalue())
        events = read_events(path=self.record_file)
        error = next(event for event in events if event["event"] == "error")
        self.assertEqual(error["signal_number"], signal.SIGTERM)

    def test_primary_runner_error_survives_error_recording_failure(self) -> None:
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[5] = str(self.root)
        with mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, EXIT_RUNNER_ERROR)
        self.assertIn("could not record the error event", stderr.getvalue())
        self.assertNotIn("Traceback", stderr.getvalue())

    def test_signal_during_error_record_preserves_signal_exit_and_event(self) -> None:
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[6:6] = ["--poll-interval", "0"]
        real_dumps = json.dumps
        signal_sent = False

        def signaling_dumps(entry: dict[str, object]) -> str:
            nonlocal signal_sent
            if entry.get("event") == "error" and not signal_sent:
                signal_sent = True
                os.kill(os.getpid(), signal.SIGTERM)
            return real_dumps(entry)

        with (
            mock.patch("tools.memory_runner.json.dumps", side_effect=signaling_dumps),
            mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
        ):
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        self.assertNotIn("could not record the error event", stderr.getvalue())
        events = read_events(path=self.record_file)
        error = next(event for event in events if event["event"] == "error")
        self.assertEqual(error["signal_number"], signal.SIGTERM)

    def test_signal_during_error_redaction_preserves_exit_and_ignores_repeat(
        self,
    ) -> None:
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[6:6] = ["--poll-interval", "0"]
        real_redaction = redact_error_text
        calls = 0

        def signaling_redaction(*, text: str, command: list[str]) -> str:
            nonlocal calls
            calls += 1
            if calls <= 2:
                os.kill(os.getpid(), signal.SIGTERM)
            return real_redaction(text=text, command=command)

        with (
            mock.patch(
                "tools.memory_runner.redact_error_text", side_effect=signaling_redaction
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO),
        ):
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        self.assertEqual(calls, 2)
        events = read_events(path=self.record_file)
        error = next(event for event in events if event["event"] == "error")
        self.assertEqual(error["signal_number"], signal.SIGTERM)

    def test_signal_during_initial_error_print_preserves_exit_and_event(self) -> None:
        arguments = self.arguments(command=[sys.executable, "-c", "pass"])
        arguments[6:6] = ["--poll-interval", "0"]
        real_print = print
        signal_sent = False

        def signaling_print(*values: object, file: io.StringIO) -> None:
            nonlocal signal_sent
            if not signal_sent:
                signal_sent = True
                os.kill(os.getpid(), signal.SIGTERM)
            real_print(*values, file=file)

        with (
            mock.patch("builtins.print", side_effect=signaling_print),
            mock.patch("sys.stderr", new_callable=io.StringIO),
        ):
            exit_code = main(arguments=arguments)
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        events = read_events(path=self.record_file)
        error = next(event for event in events if event["event"] == "error")
        self.assertEqual(error["signal_number"], signal.SIGTERM)

    def test_signal_during_final_record_keeps_the_measured_peak(self) -> None:
        real_dumps = json.dumps

        def signaling_dumps(entry: dict[str, object]) -> str:
            if entry.get("event") == "completed":
                os.kill(os.getpid(), signal.SIGTERM)
            return real_dumps(entry)

        with mock.patch("tools.memory_runner.json.dumps", side_effect=signaling_dumps):
            exit_code = main(
                arguments=self.arguments(command=[sys.executable, "-c", "pass"])
            )
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        events = read_events(path=self.record_file)
        error = next(event for event in events if event["event"] == "error")
        self.assertEqual(error["signal_number"], signal.SIGTERM)
        self.assertIsInstance(error["peak_rss_mib"], float)

    def test_cleanup_signals_during_directory_and_lock_setup_are_journaled(
        self,
    ) -> None:
        for signum in CLEANUP_SIGNALS:
            for stage in ("directory", "lock"):
                with self.subTest(signal=signum, stage=stage):
                    self.record_file.unlink(missing_ok=True)
                    self.lock_file.unlink(missing_ok=True)

                    def interrupt(
                        *args: object, _signum: int = signum, **kwargs: object
                    ) -> None:
                        del args, kwargs
                        os.kill(os.getpid(), _signum)

                    patcher = (
                        mock.patch("pathlib.Path.mkdir", side_effect=interrupt)
                        if stage == "directory"
                        else mock.patch(
                            "tools.memory_runner.acquire_lock", side_effect=interrupt
                        )
                    )
                    with (
                        patcher,
                        mock.patch("sys.stderr", new_callable=io.StringIO) as stderr,
                    ):
                        exit_code = main(
                            arguments=self.arguments(
                                command=[sys.executable, "-c", "pass"]
                            )
                        )
                    self.assertEqual(exit_code, 128 + signum)
                    self.assertNotIn("Traceback", stderr.getvalue())
                    events = read_events(path=self.record_file)
                    error = next(event for event in events if event["event"] == "error")
                    self.assertEqual(error["signal_number"], signum)

    def test_command_string_does_not_execute_shell_operators(self) -> None:
        escaped = self.root / "escaped"
        exit_code = main(
            arguments=[
                "--cap-mib",
                "256",
                "--lock-file",
                str(self.lock_file),
                "--record-file",
                str(self.record_file),
                "--command-string",
                f"sleep 0.01; touch {escaped}",
            ]
        )
        self.assertNotEqual(exit_code, 0)
        self.assertFalse(escaped.exists())

    def test_refuses_a_second_concurrent_process(self) -> None:
        # The lock is held by another PROCESS, not just another handle:
        # a live bounded run of a slow command, then a second invocation.
        first = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve().parents[3] / "tools" / "memory_runner.py"),
                *self.arguments(
                    command=[sys.executable, "-c", "import time; time.sleep(30)"]
                ),
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        self.addCleanup(first.kill)
        try:
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline:
                if self.record_file.exists() and "start" in self.record_file.read_text(
                    encoding="utf-8"
                ):
                    break
                time.sleep(0.05)
            else:
                self.fail("the first bounded run never recorded its start")
            exit_code = main(
                arguments=self.arguments(command=[sys.executable, "-c", "pass"])
            )
            self.assertEqual(exit_code, EXIT_LOCK_REFUSED)
        finally:
            first.kill()
            first.wait()
            # The runner's own child sits in its own process group and
            # would outlive the killed runner: reap it too.
            if self.record_file.exists():
                for line in self.record_file.read_text(encoding="utf-8").splitlines():
                    entry = json.loads(line)
                    if entry["event"] == "start":
                        try:
                            os.killpg(int(entry["pgid"]), signal.SIGKILL)
                        except ProcessLookupError:
                            pass

    def test_swapped_lock_and_record_paths_preserve_the_active_journal(self) -> None:
        first_lock = self.root / "first.lock"
        first_record = self.root / "first.jsonl"
        first_lock.write_text("first-lock-sentinel\n", encoding="utf-8")
        first_record.write_text("first-record-sentinel\n", encoding="utf-8")
        first = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve().parents[3] / "tools" / "memory_runner.py"),
                "--cap-mib",
                "256",
                "--lock-file",
                str(first_lock),
                "--record-file",
                str(first_record),
                "--",
                sys.executable,
                "-c",
                "import time; time.sleep(30)",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        pgid: int | None = None
        try:
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline:
                if first_record.exists():
                    lines = first_record.read_text(encoding="utf-8").splitlines()
                    start: dict[str, object] | None = None
                    for line in lines:
                        if not line.startswith("{"):
                            continue
                        entry = json.loads(line)
                        if entry.get("event") == "start":
                            start = entry
                            break
                    if start is not None:
                        raw_pgid = start.get("pgid")
                        if type(raw_pgid) is not int:
                            self.fail("start event has no integer pgid")
                        pgid = raw_pgid
                        break
                time.sleep(0.05)
            else:
                self.fail("the first bounded run never recorded its start")
            second_exit = main(
                arguments=[
                    "--cap-mib",
                    "256",
                    "--lock-file",
                    str(first_record),
                    "--record-file",
                    str(first_lock),
                    "--",
                    sys.executable,
                    "-c",
                    "pass",
                ]
            )
            self.assertEqual(second_exit, EXIT_LOCK_REFUSED)
            self.assertTrue(
                first_record.read_text(encoding="utf-8").startswith(
                    "first-record-sentinel\n"
                )
            )
            self.assertTrue(
                first_lock.read_text(encoding="utf-8").startswith(
                    "first-lock-sentinel\n"
                )
            )
            self.assertEqual(
                first_record.read_text(encoding="utf-8").count('"event": "start"'), 1
            )
        finally:
            if first.poll() is None:
                first.kill()
            first.wait()
            if pgid is not None:
                try:
                    os.killpg(pgid, signal.SIGKILL)
                except ProcessLookupError:
                    pass

    def test_sigterm_cleans_the_group_and_releases_the_lock(self) -> None:
        first = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve().parents[3] / "tools" / "memory_runner.py"),
                *self.arguments(command=[sys.executable, "-c", SIGNAL_WORKLOAD]),
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        pgid: int | None = None
        try:
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline:
                if self.record_file.exists() and "start" in self.record_file.read_text(
                    encoding="utf-8"
                ):
                    break
                time.sleep(0.05)
            else:
                self.fail("the first bounded run never recorded its start")
            recorded = [
                json.loads(line)
                for line in self.record_file.read_text(encoding="utf-8").splitlines()
            ]
            start = next(entry for entry in recorded if entry["event"] == "start")
            pgid = int(start["pgid"])
            time.sleep(0.2)
            first.send_signal(signal.SIGTERM)
            self.assertEqual(first.wait(timeout=10), 128 + signal.SIGTERM)
            recorded = [
                json.loads(line)
                for line in self.record_file.read_text(encoding="utf-8").splitlines()
            ]
            error = next(entry for entry in recorded if entry["event"] == "error")
            self.assertEqual(error["signal_number"], signal.SIGTERM)
            self.assertEqual(error["cap_mib"], 256)
            self.assertTrue(group_is_empty_eventually(pgid=pgid))
            second_exit = main(
                arguments=self.arguments(command=[sys.executable, "-c", "pass"])
            )
            self.assertEqual(second_exit, 0)
        finally:
            if first.poll() is None:
                first.kill()
                first.wait()
            if pgid is not None:
                try:
                    os.killpg(pgid, signal.SIGKILL)
                except ProcessLookupError:
                    pass

    def test_signal_during_spawn_still_cleans_the_process(self) -> None:
        real_popen = subprocess.Popen
        created_pgids: list[int] = []

        def signaling_popen(
            command: list[str], *, preexec_fn: Callable[[], None]
        ) -> subprocess.Popen[bytes]:
            process = real_popen(command, preexec_fn=preexec_fn)
            created_pgids.append(process.pid)
            os.kill(os.getpid(), signal.SIGTERM)
            return process

        with mock.patch(
            "tools.memory_runner.subprocess.Popen", side_effect=signaling_popen
        ):
            exit_code = main(
                arguments=self.arguments(
                    command=[sys.executable, "-c", "import time; time.sleep(30)"]
                )
            )
        self.assertEqual(exit_code, 128 + signal.SIGTERM)
        self.assertEqual(len(created_pgids), 1)
        self.assertTrue(group_is_empty_eventually(pgid=created_pgids[0]))


class MakeBoundaryTest(unittest.TestCase):
    """The real Make recipe keeps shell operators inside the runner."""

    def test_make_recipe_cannot_escape_the_command_string(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            escaped = root / "escaped"
            record_file = root / "events.jsonl"
            environment = os.environ.copy()
            environment.update(
                {
                    "XDG_CACHE_HOME": str(root / "cache"),
                    "LISAGE_MEMORY_LOCK_FILE": str(root / "lock"),
                    "LISAGE_MEMORY_RECORD_FILE": str(record_file),
                }
            )
            completed = subprocess.run(
                [
                    "make",
                    "-C",
                    str(Path(__file__).resolve().parents[3]),
                    "run-bounded",
                    "CAP_MIB=256",
                    f"CMD=sleep 0.01; touch {escaped}",
                ],
                capture_output=True,
                text=True,
                check=False,
                env=environment,
            )
            self.assertNotEqual(completed.returncode, 0)
            self.assertFalse(escaped.exists())
            events = read_events(path=record_file)
            self.assertEqual(events[0]["schema_version"], EVENT_SCHEMA_VERSION)

    def test_make_functions_are_passed_literally_without_parent_expansion(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            for variable in ("CMD", "CAP_MIB"):
                with self.subTest(variable=variable):
                    escaped = root / f"expanded-{variable}"
                    record_file = root / f"events-{variable}.jsonl"
                    environment = os.environ.copy()
                    environment.update(
                        {
                            "XDG_CACHE_HOME": str(root / f"cache-{variable}"),
                            "LISAGE_MEMORY_LOCK_FILE": str(root / f"lock-{variable}"),
                            "LISAGE_MEMORY_RECORD_FILE": str(record_file),
                        }
                    )
                    assignments = {
                        "CMD": f"{sys.executable} -c pass",
                        "CAP_MIB": "256",
                    }
                    assignments[variable] = f"$(shell touch {escaped})"
                    completed = subprocess.run(
                        [
                            "make",
                            "-C",
                            str(Path(__file__).resolve().parents[3]),
                            "run-bounded",
                            f"CAP_MIB={assignments['CAP_MIB']}",
                            f"CMD={assignments['CMD']}",
                        ],
                        capture_output=True,
                        text=True,
                        check=False,
                        env=environment,
                    )
                    self.assertNotEqual(completed.returncode, 0)
                    self.assertFalse(escaped.exists())
                    self.assertNotIn("Traceback", completed.stderr)

    def test_make_dry_run_does_not_echo_sensitive_values(self) -> None:
        completed = subprocess.run(
            [
                "make",
                "-n",
                "-C",
                str(Path(__file__).resolve().parents[3]),
                "run-bounded",
                "CAP_MIB=256",
                "CMD=prog --api-key=DUMMY_SECRET",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(completed.returncode, 0)
        self.assertNotIn("DUMMY_SECRET", completed.stdout + completed.stderr)
        self.assertIn("LISAGE_CMD", completed.stdout)


class EventSchemaTest(unittest.TestCase):
    """Persisted events are versioned and readers fail closed."""

    def test_main_writes_events_the_versioned_reader_accepts(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            record_file = root / "events.jsonl"
            exit_code = main(
                arguments=[
                    "--cap-mib",
                    "256",
                    "--lock-file",
                    str(root / "lock"),
                    "--record-file",
                    str(record_file),
                    "--",
                    sys.executable,
                    "-c",
                    "pass",
                ]
            )
            self.assertEqual(exit_code, 0)
            events = read_events(path=record_file)
            self.assertEqual(events[0]["schema_version"], EVENT_SCHEMA_VERSION)

    def test_reader_rejects_missing_unknown_and_boolean_versions(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            record_file = Path(temporary_directory) / "events.jsonl"
            for payload in (
                {"event": "start"},
                {"schema_version": 2, "event": "start"},
                {"schema_version": True, "event": "start"},
            ):
                with self.subTest(payload=payload):
                    record_file.write_text(json.dumps(payload) + "\n", encoding="utf-8")
                    with self.assertRaises(RunnerError):
                        read_events(path=record_file)


class ContractTest(unittest.TestCase):
    """The documented contract: literal exit codes and a machine-wide lock."""

    def test_exit_codes_are_the_documented_literals(self) -> None:
        self.assertEqual(EXIT_LOCK_REFUSED, 2)
        self.assertEqual(EXIT_MEMORY_STOP, 3)
        self.assertEqual(EXIT_RUNNER_ERROR, 4)

    def test_default_lock_file_is_machine_wide(self) -> None:
        self.assertTrue(DEFAULT_LOCK_FILE.is_absolute())

    def test_relative_cache_home_is_anchored_at_home(self) -> None:
        with mock.patch.dict(os.environ, {"XDG_CACHE_HOME": ".cache"}):
            self.assertEqual(default_cache_home(), (Path.home() / ".cache").resolve())

    def test_usage_errors_use_the_runner_error_exit_code(self) -> None:
        for arguments in (
            [],
            ["--cap-mib", "256 --no-hard-limit", "--", "pass"],
            ["--cap-mib", "256"],
        ):
            with self.subTest(arguments=arguments):
                with self.assertRaises(SystemExit) as context:
                    main(arguments=arguments)
                self.assertEqual(context.exception.code, EXIT_RUNNER_ERROR)

    def test_command_string_preserves_quoted_arguments(self) -> None:
        command = parse_command(arguments=[], command_string="prog 'two words' plain")
        self.assertEqual(command, ["prog", "two words", "plain"])

    def test_command_string_rejects_mixed_or_empty_commands(self) -> None:
        for arguments, command_string in (
            (["--", "prog"], "other"),
            ([], "  "),
        ):
            with (
                self.subTest(arguments=arguments, command_string=command_string),
                self.assertRaises(RunnerError),
            ):
                parse_command(arguments=arguments, command_string=command_string)


class RedactionTest(unittest.TestCase):
    """Recorded commands never carry secrets."""

    def test_redact_command_hides_flag_values_and_url_credentials(self) -> None:
        redacted = redact_command(
            command=[
                "prog",
                "--api-key",
                "DUMMY_SECRET",
                "--private-key",
                "DUMMY_SECRET",
                "--root.password=DUMMY_SECRET",
                "--key",
                "DUMMY_SECRET",
                "--url",
                "https://user:DUMMY_SECRET@example.invalid/repo",
                "https://example.invalid/repo?token=DUMMY_SECRET",
                "https://example.invalid/repo#access_token=DUMMY_SECRET",
                "https://account.blob.core.windows.net/c?sv=2024-01-01&sig=DUMMY_SECRET",
                "https://example.invalid/repo?access%5Ftoken=DUMMY_SECRET",
                "https://example.invalid/repo?access%255Ftoken=DUMMY_SECRET",
                "https://example.invalid/repo?api.key=DUMMY_SECRET",
                "https://example.invalid/repo?root.password=DUMMY_SECRET",
                "plain",
            ]
        )
        joined = " ".join(redacted)
        self.assertNotIn("DUMMY_SECRET", joined)
        self.assertIn("<redacted>", joined)
        self.assertIn("plain", joined)
        self.assertEqual(redacted[1], "<redacted>")

    def test_redact_command_hides_multi_at_url_userinfo(self) -> None:
        redacted = redact_command(
            command=["https://user@example:DUMMY_SECRET@example.invalid/repo"]
        )
        self.assertEqual(redacted, ["https://<redacted>@example.invalid/repo"])
        self.assertNotIn("DUMMY_SECRET", " ".join(redacted))

    def test_redaction_does_not_consume_the_next_sensitive_flag_as_a_value(
        self,
    ) -> None:
        redacted = redact_command(
            command=[
                "prog",
                "--tokenDUMMY_SECRET",
                "--access-token",
                "DUMMY_SECRET",
            ]
        )
        self.assertNotIn("DUMMY_SECRET", " ".join(redacted))
        self.assertEqual(redacted[-1], "<redacted>")

    def test_redact_command_hides_equals_and_attached_flag_values(self) -> None:
        redacted = redact_command(
            command=[
                "prog",
                "--api-key=DUMMY_SECRET",
                "plain",
                "--tokenDUMMY_SECRET",
                "--access-token=DUMMY_SECRET",
                "--client-secret",
                "DUMMY_SECRET",
                "last",
            ]
        )
        joined = " ".join(redacted)
        self.assertNotIn("DUMMY_SECRET", joined)
        self.assertIn("--api-key=<redacted>", joined)
        self.assertIn("plain", joined)
        self.assertIn("last", joined)

    def test_redact_command_hides_short_and_attached_sensitive_flags(self) -> None:
        redacted = redact_command(
            command=[
                "prog",
                "-p",
                "DUMMY_SECRET",
                "-k=DUMMY_SECRET",
                "-tDUMMY_SECRET",
                "plain",
            ]
        )
        joined = " ".join(redacted)
        self.assertNotIn("DUMMY_SECRET", joined)
        self.assertIn("-k=<redacted>", joined)
        self.assertEqual(redacted[-1], "plain")

    def test_argument_text_redaction_covers_flags_and_invalid_quoting(self) -> None:
        for message in (
            "unrecognized arguments: --api-key=DUMMY_SECRET -p DUMMY_SECRET",
            "unrecognized arguments: --api-key=x DUMMY_SECRET",
            "unrecognized '--api-key=DUMMY_SECRET",
        ):
            with self.subTest(message=message):
                redacted = redact_argument_text(text=message)
                self.assertNotIn("DUMMY_SECRET", redacted)
                self.assertIn("<redacted>", redacted)

    def test_error_text_redaction_covers_repr_control_characters(self) -> None:
        for control_character in ("\n", "\r", "\t", "\x00"):
            argument = f"--api-key=DUMMY_SECRET{control_character}TOKEN"
            for text in (f"failed: {argument}", f"failed: {argument!r}"):
                with self.subTest(control=repr(control_character), text=text):
                    redacted = redact_error_text(text=text, command=[argument])
                    self.assertNotIn("DUMMY_SECRET", redacted)
                    self.assertNotIn("TOKEN", redacted)
                    self.assertIn("<redacted>", redacted)

    def test_start_event_redacts_secrets_in_the_record_file(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            record_file = root / "events.jsonl"
            exit_code = main(
                arguments=[
                    "--cap-mib",
                    "256",
                    "--lock-file",
                    str(root / "lock"),
                    "--record-file",
                    str(record_file),
                    "--",
                    sys.executable,
                    "-c",
                    "pass",
                    "--api-key=DUMMY_SECRET",
                ]
            )
            self.assertEqual(exit_code, 0)
            recorded = record_file.read_text(encoding="utf-8")
            self.assertNotIn("DUMMY_SECRET", recorded)
            self.assertIn("<redacted>", recorded)


class CleanupOnFailureTest(unittest.TestCase):
    """No process of the group outlives the run, even on failure."""

    def test_group_is_stopped_when_recording_fails(self) -> None:
        pgids: list[int] = []

        def failing_sink(event: str, fields: dict[str, object]) -> None:
            if event == "start":
                pgids.append(integer_field(fields=fields, name="pgid"))
            if event == "orphan-cleanup":
                raise OSError("record sink failed")

        with self.assertRaises(RunnerError) as context:
            run_bounded(
                command=[sys.executable, "-c", PARENT_EXITS_WITH_SLEEP],
                cap_mib=256,
                poll_interval_seconds=0.2,
                hard_limit=False,
                record_event=failing_sink,
            )
        self.assertIsInstance(context.exception.__cause__, OSError)
        self.assertIsNotNone(context.exception.peak_rss_mib)
        self.assertEqual(len(pgids), 1)
        self.assertTrue(group_is_empty_eventually(pgid=pgids[0]))

    def test_cleanup_failure_still_reaps_and_preserves_both_causes(self) -> None:
        process = mock.Mock()
        process.pid = 4242
        process.wait.return_value = 0

        def failing_sink(event: str, fields: dict[str, object]) -> None:
            raise OSError("record sink failed")

        def signaling_stop(**kwargs: object) -> bool:
            os.kill(os.getpid(), signal.SIGTERM)
            raise RunnerError("active processes survived")

        previous_handler = signal.signal(signal.SIGTERM, handle_cleanup_signal)
        try:
            with (
                mock.patch(
                    "tools.memory_runner.spawn_command", return_value=(process, False)
                ),
                mock.patch(
                    "tools.memory_runner.stop_group", side_effect=signaling_stop
                ),
                self.assertRaises(RunnerError) as context,
            ):
                run_bounded(
                    command=["fixture"],
                    cap_mib=256,
                    hard_limit=False,
                    record_event=failing_sink,
                )
        finally:
            signal.signal(signal.SIGTERM, previous_handler)
        process.wait.assert_called_once()
        original = context.exception.__cause__
        assert isinstance(original, OSError)
        assert isinstance(original.__cause__, RunnerError)
        self.assertEqual(str(original.__cause__), "active processes survived")


class InputValidationTest(unittest.TestCase):
    """Invalid monitoring parameters are refused before any spawn."""

    def test_invalid_parameters_raise_runner_error(self) -> None:
        capture = EventCapture()
        for overrides in (
            {"cap_mib": 0},
            {"cap_mib": 10**400},
            {"cap_mib": 256, "poll_interval_seconds": 0.0},
            {"cap_mib": 256, "soft_fraction": 0.0},
            {"cap_mib": 256, "soft_fraction": 1.5},
            {"cap_mib": 256, "grace_seconds": -1.0},
            {"cap_mib": 256, "poll_interval_seconds": float("nan")},
            {"cap_mib": 256, "poll_interval_seconds": float("inf")},
            {"cap_mib": 256, "soft_fraction": float("nan")},
            {"cap_mib": 256, "grace_seconds": float("inf")},
        ):
            with self.assertRaises(RunnerError, msg=str(overrides)):
                run_bounded(
                    command=[sys.executable, "-c", "pass"],
                    record_event=capture.record,
                    **overrides,
                )


if __name__ == "__main__":
    unittest.main()
