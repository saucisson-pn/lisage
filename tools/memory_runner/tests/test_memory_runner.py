"""Tests of the bounded-memory runner (stdlib unittest).

The memory hog fixtures are small Python one-liners: one allocates
unboundedly until the monitor stops the group (with a `sleep` grandchild
to prove no orphan survives), one allocates a fixed block that the
RLIMIT_AS hard limit refuses. Every case runs in a temporary directory
with its own lock and record files.
"""

from __future__ import annotations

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

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from memory_runner import (
    DEFAULT_LOCK_FILE,
    EVENT_SCHEMA_VERSION,
    EXIT_LOCK_REFUSED,
    EXIT_MEMORY_STOP,
    EXIT_RUNNER_ERROR,
    RunnerError,
    acquire_lock,
    default_cache_home,
    main,
    parse_command,
    process_group_members,
    process_group_rss_bytes,
    process_rss_bytes,
    read_events,
    redact_command,
    run_bounded,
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
SIGNAL_WORKLOAD = (
    "import subprocess, time\nsubprocess.Popen(['sleep', '60'])\ntime.sleep(30)\n"
)
GROUP_CLEANUP_TIMEOUT_SECONDS = 5.0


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
        """Poll until the init process reaps every member of the group."""
        self.assertTrue(group_is_empty_eventually(pgid=pgid))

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

    def test_hard_limit_refuses_an_allocation_above_the_cap(self) -> None:
        exit_code = run_bounded(
            command=[sys.executable, "-c", FIXED_ALLOCATION],
            cap_mib=256,
            record_event=self.capture.record,
        )
        self.assertNotEqual(exit_code, 0)
        self.assertEqual(self.capture.names(), ["start", "completed"])
        self.assertNotEqual(self.capture.fields_of("completed")["exit_code"], 0)

    def test_same_allocation_succeeds_without_the_hard_limit(self) -> None:
        # Contrast case: the 512 MiB allocation fits the machine but not
        # the 256 MiB cap, so only the hard limit can refuse it.
        exit_code = run_bounded(
            command=[sys.executable, "-c", FIXED_ALLOCATION],
            cap_mib=2048,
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
        pgid = int(self.capture.fields_of("start")["pgid"])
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
        pgid = int(self.capture.fields_of("start")["pgid"])
        self.assert_group_empty(pgid=pgid)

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
        self.assertIsInstance(cleanup["peak_rss_mib"], float)
        self.assertGreaterEqual(cleanup["peak_rss_mib"], 0.0)
        pgid = int(self.capture.fields_of("start")["pgid"])
        self.assert_group_empty(pgid=pgid)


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
        self.assertIsNotNone(handle)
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
                str(Path(__file__).resolve().parents[1] / "src" / "memory_runner.py"),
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

    def test_sigterm_cleans_the_group_and_releases_the_lock(self) -> None:
        first = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve().parents[1] / "src" / "memory_runner.py"),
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
        ) -> subprocess.Popen:
            process = real_popen(command, preexec_fn=preexec_fn)
            created_pgids.append(process.pid)
            os.kill(os.getpid(), signal.SIGTERM)
            return process

        with mock.patch("memory_runner.subprocess.Popen", side_effect=signaling_popen):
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
                "--url",
                "https://user:DUMMY_SECRET@example.invalid/repo",
                "plain",
            ]
        )
        joined = " ".join(redacted)
        self.assertNotIn("DUMMY_SECRET", joined)
        self.assertIn("<redacted>", joined)
        self.assertIn("plain", joined)
        self.assertEqual(redacted[1], "<redacted>")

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
                pgids.append(int(fields["pgid"]))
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


class InputValidationTest(unittest.TestCase):
    """Invalid monitoring parameters are refused before any spawn."""

    def test_invalid_parameters_raise_runner_error(self) -> None:
        capture = EventCapture()
        for overrides in (
            {"cap_mib": 0},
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
