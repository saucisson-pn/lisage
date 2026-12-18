#!/usr/bin/env python3
"""Phase 2 order pipeline: one prepared file per model, reproducible
from a clean checkout.

Candidates (deterministic heuristics, no order tool, no measurement):
  doc     document order of the raw model (baseline)
  bfs     BFS over the place-adjacency graph (places sharing a transition),
          starting from initially-marked places
  mindeg  greedy min-degree on the same graph

Selection rule (stated, reproducible): the candidate with the smallest
total transition span, where the span of a transition is
max(level of its support) - min(level of its support); ties go to doc.
The span is the classic static-order quality proxy (cutwidth-like): it
rewards orders that keep each transition's support contiguous, which is
exactly what the measured order study found (doc wins on the
replicated-module models where document order already groups modules,
min-degree wins on the irregular small models).

Inputs:  bench/models/mcc/*.pnml (raw, committed) + philosophers.
Outputs: bench/orders/prepared/<model>.pnml  (places reordered)
         bench/orders/prepared/<model>.order  (level l = place id on line l+1)

Usage: python3 bench/orders/prepare_orders.py [--check]
  --check  verify the committed prepared files are reproduced exactly.
"""

from __future__ import annotations

import argparse
import heapq
import re
import sys
from collections import deque
from pathlib import Path
import subprocess

REPO = Path(__file__).resolve().parents[2]
RAW = REPO / "bench" / "models" / "mcc"
PHIL = REPO / "crates" / "bench" / "models"
OUT = REPO / "bench" / "orders" / "prepared"

PLACE_RE = re.compile(r'<place\b[^>]*id="([^"]+)"[^>]*>.*?</place>', re.S)
ARC_RE = re.compile(r'<arc\b[^>]*source="([^"]+)"[^>]*target="([^"]+)"')
TRANS_RE = re.compile(r'<transition\b[^>]*id="([^"]+)"')
INIT_RE = re.compile(r"<initialMarking>\s*<text>(\d+)</text>", re.S)


def parse(path: Path):
    text = path.read_text()
    places = []
    for m in PLACE_RE.finditer(text):
        im = INIT_RE.search(m.group(0))
        places.append((m.group(1), int(im.group(1)) if im else 0, m.group(0)))
    arcs = ARC_RE.findall(text)
    trans = TRANS_RE.findall(text)
    return text, places, arcs, trans


def adjacency(places, arcs, trans):
    index = {p[0]: i for i, p in enumerate(places)}
    t_places = {t: set() for t in trans}
    for s, t in arcs:
        if s in index and t in t_places:
            t_places[t].add(s)
        elif t in index and s in t_places:
            t_places[s].add(t)
    adj = [set() for _ in places]
    for t, ps in t_places.items():
        ps = sorted(ps)
        for a in ps:
            for b in ps:
                if a != b:
                    adj[index[a]].add(index[b])
    return adj, t_places


def order_doc(places, arcs, trans):
    return [p[0] for p in places]


def order_bfs(places, arcs, trans):
    adj, _ = adjacency(places, arcs, trans)
    marked = [i for i, p in enumerate(places) if p[1] > 0]
    seen = set(marked)
    queue = deque(sorted(marked))
    out = []
    while queue:
        i = queue.popleft()
        out.append(i)
        for j in sorted(adj[i]):
            if j not in seen:
                seen.add(j)
                queue.append(j)
    for i in range(len(places)):
        if i not in seen:
            out.append(i)
    return [places[i][0] for i in out]


def order_mindeg(places, arcs, trans):
    adj, _ = adjacency(places, arcs, trans)
    n = len(places)
    alive = [True] * n
    degree = [len(adj[i]) for i in range(n)]
    heap = [(degree[i], i) for i in range(n)]
    heapq.heapify(heap)
    out = []
    remaining = n
    while remaining:
        while heap and not alive[heap[0][1]]:
            heapq.heappop(heap)
        d, i = heapq.heappop(heap)
        if not alive[i]:
            continue
        alive[i] = False
        remaining -= 1
        out.append(i)
        for j in adj[i]:
            if alive[j]:
                degree[j] -= 1
                heapq.heappush(heap, (degree[j], j))
    return [places[i][0] for i in out]


def total_span(order, arcs, trans):
    level = {pid: l for l, pid in enumerate(order)}
    t_places = {t: set() for t in trans}
    for s, t in arcs:
        if t in t_places:
            t_places[t].add(s)
        elif s in t_places:
            t_places[s].add(t)
    span = 0
    for t, ps in t_places.items():
        levels = [level[p] for p in ps if p in level]
        if levels:
            span += max(levels) - min(levels)
    return span


def reorder_pnml(text: str, places, new_order: list[str]) -> str:
    """Permute the <place> blocks to new_order, keeping every other
    element at its original position: the document order of the places
    becomes new_order, transitions/arcs untouched (they reference ids)."""
    by_id = {p[0]: p[2] for p in places}
    positions = [m.span() for m in PLACE_RE.finditer(text)]
    assert len(positions) == len(places)
    out = []
    cursor = 0
    for (start, end), pid in zip(positions, new_order):
        out.append(text[cursor:start])
        out.append(by_id[pid])
        cursor = end
    out.append(text[cursor:])
    return "".join(out)


def prepare(model_path: Path, out_dir: Path) -> tuple[str, str]:
    text, places, arcs, trans = parse(model_path)
    candidates = {
        "doc": order_doc(places, arcs, trans),
        "bfs": order_bfs(places, arcs, trans),
        "mindeg": order_mindeg(places, arcs, trans),
    }
    scored = sorted(
        ((total_span(order, arcs, trans), name, order) for name, order in candidates.items()),
        key=lambda x: (x[0], x[1] != "doc", x[1]),
    )
    span, choice, order = scored[0]
    name = model_path.stem
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / f"{name}.order").write_text("\n".join(order) + "\n")
    (out_dir / f"{name}.pnml").write_text(reorder_pnml(text, places, order))
    return choice, f"span={span}"


def write_variants(model_path: Path, out_dir: Path) -> None:
    """All candidate orders as prepared files (for cmp-3 per-tool optimal)."""
    text, places, arcs, trans = parse(model_path)
    out_dir.mkdir(parents=True, exist_ok=True)
    for name, order in (("doc", order_doc(places, arcs, trans)),
                        ("bfs", order_bfs(places, arcs, trans)),
                        ("mindeg", order_mindeg(places, arcs, trans))):
        (out_dir / f"{model_path.stem}.{name}.pnml").write_text(reorder_pnml(text, places, order))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    models = sorted(RAW.glob("*.pnml")) + sorted(PHIL.glob("philosophers-n*.pnml"))
    # the philosophers ladder: generate the missing sizes (63, 256, 1024)
    ladder = REPO / "bench" / "models" / "philosophers"
    ladder.mkdir(parents=True, exist_ok=True)
    for n in (63, 256, 1024):
        target = ladder / f"philosophers-n{n}.pnml"
        if not target.exists():
            subprocess.run([sys.executable, "scripts/gen_philosophers_pnml.py", str(n), str(target)],
                           check=True, cwd=REPO)
        models.append(target)
    if not models:
        print("no models found", file=sys.stderr)
        return 1
    for model in models:
        choice, info = prepare(model, OUT)
        write_variants(model, REPO / "bench" / "orders" / "variants")
        print(f"{model.name}: order={choice} {info}")
    if args.check:
        done = subprocess.run(["git", "status", "--porcelain", str(OUT)],
                            capture_output=True, text=True, cwd=REPO)
        if done.stdout.strip():
            print("prepared files differ from the committed ones:", file=sys.stderr)
            print(done.stdout, file=sys.stderr)
            return 1
        print("prepared files reproduce the committed ones exactly")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
