"""Entry point of the local harness scripts (M2-15, issue #27).

``python -m scripts <subcommand>`` dispatches to the registered
runners. This package carries only the local, never-in-CI harness
drivers of the witness confrontation (ADR-0107): the campaign
orchestrator and the machine fingerprint. The protocol drivers
(review, merge, and the rest) are the pinned gabarit package
(ADR-0018), never a copied directory.
"""

from __future__ import annotations

import argparse
import sys
from typing import TYPE_CHECKING, cast

from scripts import bench_confrontation, machine_fingerprint

if TYPE_CHECKING:
    from collections.abc import Callable, Sequence


# `Sequence` is TYPE_CHECKING-only; safe because `from __future__ import
# annotations` keeps the annotation lazy at runtime.
def main(argv: Sequence[str]) -> int:
    """Parse the subcommand and dispatch to its runner."""
    parser = argparse.ArgumentParser(prog="python -m scripts", description=__doc__)
    subparsers = parser.add_subparsers(dest="subcommand", required=True)
    bench_confrontation.register(subparsers=subparsers)
    machine_fingerprint.register(subparsers=subparsers)
    arguments = parser.parse_args(argv)
    # set_defaults(runner=...) installs the runner on the parsed
    # namespace; this cast is the single checked boundary of that
    # dynamic attribute.
    runner = cast("Callable[[argparse.Namespace], int]", arguments.runner)
    return runner(arguments=arguments)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
