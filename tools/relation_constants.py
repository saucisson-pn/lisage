#!/usr/bin/env python3
"""Cross-check constants of a PNML charge, outside the Rust sources (M11-3, issue #162).

Computes what a new corpus model must pin before any measurement
runs: the BDD node count and the satisfying-assignment count of
the charge the witnesses build. Replays, independently of the Rust
code, the charge semantics of `table_relation` in
`crates/bench/src/charges.rs` - the transition relation of a
1-safe P/T net over 2p variables: bit i = place i in document
order, bits 0..p the current marking, bits p..2p the next marking,
T(x,x') = OR_t [ enabled(t,x) AND x' == ((x AND NOT pre(t)) OR
post(t)) ] - and the counting convention of the witnesses (M2-15:
a plain ROBDD, distinct reachable nodes counted, terminals
included, bit l of the table index = variable l, variable 0 at
the root).

Validated against the two pinned pairs of the corpus: SwimmingPool-1
(1859 nodes / 1408 satisfactions) and erk-000001 (9721 / 8672).
`tools/test_relation_constants.sh` keeps the validation honest at
every run: the day this simulator drifts from the Rust charge
semantics, the self-test fails before any new charge trusts it.
"""

import argparse
import sys
import xml.etree.ElementTree as ET
from typing import NewType, TypeGuard

ModelPath = NewType("ModelPath", str)
PlaceId = NewType("PlaceId", str)
TransitionId = NewType("TransitionId", str)
ArcEndpoint = PlaceId | TransitionId
NodeCount = NewType("NodeCount", int)
SatisfactionCount = NewType("SatisfactionCount", int)

FIRST_INTERNAL_NODE_ID = 2


def parse_node_count(text: str) -> NodeCount:
    """Parse one expected node count from the command line."""
    return NodeCount(int(text))


def parse_satisfaction_count(text: str) -> SatisfactionCount:
    """Parse one expected satisfaction count from the command line."""
    return SatisfactionCount(int(text))


def is_place(
    endpoint: ArcEndpoint, *, index_of: dict[PlaceId, int]
) -> TypeGuard[PlaceId]:
    """Whether the arc endpoint names a place of the charge."""
    return endpoint in index_of


def parse_pnml(
    path: ModelPath,
) -> tuple[list[PlaceId], list[TransitionId], list[tuple[ArcEndpoint, ArcEndpoint]]]:
    """Places and transitions in document order, arcs as (source, target)."""
    root = ET.parse(path).getroot()
    places: list[PlaceId] = []
    transitions: list[TransitionId] = []
    arcs: list[tuple[ArcEndpoint, ArcEndpoint]] = []
    for node in root.iter():
        tag = node.tag.split("}")[-1]
        if tag == "place":
            places.append(PlaceId(node.attrib["id"]))
        elif tag == "transition":
            transitions.append(TransitionId(node.attrib["id"]))
        elif tag == "arc":
            arcs.append(
                (PlaceId(node.attrib["source"]), PlaceId(node.attrib["target"]))
            )
    return places, transitions, arcs


def relation_table(*, place_count: int, masks: list[tuple[int, int]]) -> bytearray:
    """The truth table of the transition relation over 2p variables.

    Sparse by construction: one true entry per enabled (transition,
    current marking) pair, the reached marking is unique.
    """
    size = 1 << (2 * place_count)
    table = bytearray(size)
    for pre, post in masks:
        for current in range(1 << place_count):
            if (current & pre) == pre:
                next_marking = (current & ~pre) | post
                table[current | (next_marking << place_count)] = 1
    return table


def count_robdd(*, place_count: int, table: bytearray) -> tuple[int, int]:
    """Distinct reachable ROBDD nodes, terminals included (bottom-up).

    Terminal ids are the payload values 0/1; internal ids start at
    FIRST_INTERNAL_NODE_ID. The windows merge by block halves: the
    parent at variable l takes the low half (bit l = 0) and the
    high half (bit l = 1), a unanimous window collapses to its
    child, hash-consing is per (level, low, high) - the exact shape
    of the Rust compiler.
    """
    ids = list(table)
    child_low: dict[int, int] = {}
    child_high: dict[int, int] = {}
    next_free = FIRST_INTERNAL_NODE_ID
    for level in range(2 * place_count - 1, -1, -1):
        half = len(ids) // 2
        low = ids[:half]
        high = ids[half:]
        unique: dict[tuple[int, int], int] = {}
        mapped: list[int] = []
        append = mapped.append
        for position in range(len(low)):
            low_id = low[position]
            high_id = high[position]
            if low_id == high_id:
                append(low_id)
                continue
            key = (low_id, high_id)
            identifier = unique.get(key)
            if identifier is None:
                identifier = next_free
                next_free += 1
                unique[key] = identifier
                child_low[identifier] = low_id
                child_high[identifier] = high_id
            append(identifier)
        ids = mapped
    root = ids[0]
    seen: set[int] = set()
    stack = [root]
    while stack:
        node = stack.pop()
        if node in seen:
            continue
        seen.add(node)
        if node >= FIRST_INTERNAL_NODE_ID:
            stack.append(child_low[node])
            stack.append(child_high[node])
    return root, len(seen)


def main() -> int:
    """Parse the CLI, compute the constants, enforce the expectation flags."""
    parser = argparse.ArgumentParser(
        description="Cross-check constants of a PNML charge (M11-3, issue #162)."
    )
    parser.add_argument("model", type=ModelPath, help="path of the PNML model")
    parser.add_argument("--expect-nodes", type=parse_node_count, default=None)
    parser.add_argument(
        "--expect-satisfactions", type=parse_satisfaction_count, default=None
    )
    arguments = parser.parse_args()
    places, transitions, arcs = parse_pnml(arguments.model)
    place_count = len(places)
    index_of: dict[PlaceId, int] = {place: i for i, place in enumerate(places)}
    masks: list[tuple[int, int]] = []
    for transition in transitions:
        pre = post = 0
        for source, target in arcs:
            if is_place(source, index_of=index_of) and target == transition:
                pre |= 1 << index_of[source]
            if is_place(target, index_of=index_of) and source == transition:
                post |= 1 << index_of[target]
        masks.append((pre, post))
    table = relation_table(place_count=place_count, masks=masks)
    _root, node_count = count_robdd(place_count=place_count, table=table)
    satisfaction_count = SatisfactionCount(sum(table))
    print(f"places={place_count} transitions={len(transitions)}")
    print(f"nodes={node_count}")
    print(f"satisfactions={satisfaction_count}")
    if arguments.expect_nodes is not None and arguments.expect_nodes != node_count:
        print(
            f"node mismatch: expected {arguments.expect_nodes}, computed {node_count}",
            file=sys.stderr,
        )
        return 1
    if (
        arguments.expect_satisfactions is not None
        and arguments.expect_satisfactions != satisfaction_count
    ):
        print(
            f"satisfaction mismatch: expected {arguments.expect_satisfactions}, "
            f"computed {satisfaction_count}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
