#!/usr/bin/env python3
"""Generate the dining-philosophers P/T net as PNML (M11-8, issue #167).

The net is 1-safe: one place per philosopher state (thinking / hungry /
eating) and one place per fork, initially available. Transitions per
philosopher i (indices mod n):

- get_hungry_i : thinking_i -> hungry_i
- take_forks_i  : hungry_i + fork_i + fork_(i-1) -> eating_i
- release_i     : eating_i -> thinking_i + fork_i + fork_(i-1)

Usage: gen_philosophers_pnml.py <n> <output.pnml>
The reachable-state counts of this net are the pinned golden values
|R_n| = 20, 56, 152, 416, 1136 for n = 3..7 (crates/bench/tests).
"""

import sys

# Minimum philosophers of the ring: the dining-philosophers net is
# defined for n >= 3.
MINIMUM_PHILOSOPHERS = 3


def generate(number: int) -> str:
    """Render the 1-safe dining-philosophers net of `number` philosophers."""
    if number < MINIMUM_PHILOSOPHERS:
        raise SystemExit("n must be >= 3")
    # One module per philosopher: its three state places plus its fork,
    # contiguous so a hierarchical order with modules of 4 folds the ring.
    places: list[tuple[str, int]] = []
    for i in range(number):
        places.append((f"thinking_{i}", 1))
        places.append((f"hungry_{i}", 0))
        places.append((f"eating_{i}", 0))
        places.append((f"fork_{i}", 1))
    transitions: list[tuple[str, list[str], list[str]]] = []
    for i in range(number):
        left = (i - 1) % number
        transitions.append((f"get_hungry_{i}", [f"thinking_{i}"], [f"hungry_{i}"]))
        transitions.append(
            (
                f"take_forks_{i}",
                [f"hungry_{i}", f"fork_{i}", f"fork_{left}"],
                [f"eating_{i}"],
            )
        )
        transitions.append(
            (
                f"release_{i}",
                [f"eating_{i}"],
                [f"thinking_{i}", f"fork_{i}", f"fork_{left}"],
            )
        )
    arcs: list[tuple[str, str, str]] = []
    counter = 0
    for name, pre, post in transitions:
        for place in pre:
            arcs.append((f"a{counter}", place, name))
            counter += 1
        for place in post:
            arcs.append((f"a{counter}", name, place))
            counter += 1

    out = [
        '<?xml version="1.0"?>',
        f'<pnml><net id="philosophers-{number}"><page id="pg">',
    ]
    for name, marking in places:
        out.append(
            f'<place id="{name}"><initialMarking><text>{marking}</text></initialMarking></place>'
        )
    for name, _, _ in transitions:
        out.append(f'<transition id="{name}"></transition>')
    for identifier, source, target in arcs:
        out.append(f'<arc id="{identifier}" source="{source}" target="{target}"></arc>')
    out.append("</page></net></pnml>")
    return "".join(out)


def main() -> None:
    """Write the net of the requested size to the output path."""
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    number = int(sys.argv[1])
    with open(sys.argv[2], "w", encoding="utf-8") as handle:
        handle.write(generate(number))


if __name__ == "__main__":
    main()
