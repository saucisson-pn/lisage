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
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from memory_runner import (
    EXIT_LOCK_REFUSED,
    EXIT_MEMORY_STOP,
    acquire_lock,
    main,
    process_group_members,
    process_group_rss_bytes,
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


class RunBoundedTest(unittest.TestCase):
    """The monitoring loop: completion, hard limit, clean stop, orphans."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.capture = EventCapture()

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
        # The `sleep 60` grandchild shared the group: an empty group
        # afterwards proves the cleanup reached every child. Killed
        # processes can linger as zombies until the init of the
        # distribution reaps them, so the emptiness is polled for a
        # short deadline instead of asserted instantly.
        deadline = time.monotonic() + 5.0
        while time.monotonic() < deadline:
            if not process_group_members(pgid=pgid):
                break
            time.sleep(0.05)
        self.assertEqual(process_group_members(pgid=pgid), [])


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


if __name__ == "__main__":
    unittest.main()
