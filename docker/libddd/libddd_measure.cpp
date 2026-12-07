// Full measurement witness for libDDD (LIP6) - M2-15, issue #27,
// ADR-0107 pattern (local Docker only, never in CI).
//
// Reads on stdin: `n` (number of variables) then `2^n` values `0`/`1`
// (truth table, same input format as `cudd_count` / `oxidd_count`).
// Optional argv[1]: the charge label serialized in the JSON line.
// Writes on stdout one JSON line of the confrontation protocol (same key
// order as the orchestrator, scripts/bench_confrontation.py):
//   tool, variant, charge, parameters, time_ms, rss_max_kib, nodes, satisfactions
//
// Measured block (protocol): input reading + diagram construction +
// verification counting. Library initialization is outside the block.
// Peak RSS is the whole-process `VmHWM` (one fresh container per
// measurement, orchestrator convention).
//
// Conventions: bit l of the table index = variable l, variable 0 at the
// root (libDDD orders variables increasingly from the root, same as the
// internal mini-BDD witness). The diagram is built by bottom-up Shannon
// expansion with direct node construction (DDD(var,1,high)+DDD(var,0,low))
// memoized on (level, low, high) - the generic DDD algebra operators are
// not used. `nodes` is the cross-check convention (distinct reachable
// nodes, terminals included): libDDD drops null edges, so `GDDD::size()`
// counts the `one` terminal only when reachable; the `null` terminal is
// added back whenever the function is not constant true.
// `satisfactions` = number of satisfying assignments (count of 1s in the
// table).

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <map>
#include <vector>

#include "ddd/DDD.h"
#include "ddd/MemoryManager.h"

/// Peak process RSS in kibibytes (`VmHWM` of `/proc/self/status`).
static long rss_max_kib() {
    FILE *status = fopen("/proc/self/status", "r");
    if (!status) { fprintf(stderr, "libddd_measure: /proc/self/status unreadable\n"); exit(2); }
    char line[256];
    long rss = -1;
    while (fgets(line, sizeof line, status)) {
        if (strncmp(line, "VmHWM:", 6) == 0) {
            rss = strtol(line + 6, NULL, 10);
            break;
        }
    }
    fclose(status);
    if (rss < 0) { fprintf(stderr, "libddd_measure: VmHWM absent\n"); exit(2); }
    return rss;
}

/// Memo key of a Shannon node: (level, low, high). GDDD has a total order
/// (`operator<`, unicity of the concrete node), so a std::map suffices.
struct NodeKey {
    int level;
    DDD low;
    DDD high;
};

struct CompareNodeKey {
    bool operator()(const NodeKey &a, const NodeKey &b) const {
        if (a.level != b.level) return a.level < b.level;
        if (a.low != b.low) return a.low < b.low;
        return a.high < b.high;
    }
};

int main(int argc, char **argv) {
    const char *charge = argc > 1 ? argv[1] : "stdin";
    // Library initialization (static initializers of libDDD), outside the
    // measured block.

    // Measured block: input reading + construction + verification counting.
    auto start = std::chrono::steady_clock::now();
    int n;
    if (!(std::cin >> n)) return 1;
    size_t size = 1ul << n;
    std::vector<int> table(size);
    long satisfying = 0;
    for (size_t i = 0; i < size; i++) {
        if (!(std::cin >> table[i])) return 1;
        satisfying += table[i];
    }
    // Bottom-up Shannon expansion: layer starts as the 2^n constants,
    // then each level combines pairs into a memoized node
    // DDD(level,1,high) + DDD(level,0,low).
    std::vector<DDD> layer(size);
    for (size_t i = 0; i < size; i++)
        layer[i] = table[i] ? DDD(GDDD::one) : DDD(GDDD::null);
    std::map<NodeKey, DDD, CompareNodeKey> memo;
    for (int level = n - 1; level >= 0; level--) {
        size_t stride = 1ul << level;
        std::vector<DDD> next(stride);
        for (size_t j = 0; j < stride; j++) {
            const DDD &low = layer[j];
            const DDD &high = layer[j + stride];
            if (low == high) {
                next[j] = low;
                continue;
            }
            NodeKey key{level, low, high};
            auto found = memo.find(key);
            if (found != memo.end()) {
                next[j] = found->second;
            } else {
                DDD node = DDD(level, 1, high) + DDD(level, 0, low);
                memo.emplace(key, node);
                next[j] = node;
            }
        }
        layer = std::move(next);
    }
    const DDD &f = layer[0];
    // Node count in the cross-check convention: distinct reachable nodes,
    // terminals included. libDDD drops null edges, so size() misses the
    // null terminal unless explicitly referenced: add it back when the
    // function is not constant true.
    unsigned long nodes = f.size() + (f == GDDD::one ? 0ul : 1ul);
    double time_ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
    long rss = rss_max_kib();

    printf("{\"tool\":\"libddd\",\"variant\":\"bdd\",\"charge\":\"%s\",\"parameters\":{\"n\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%ld}\n",
           charge, n, time_ms, rss, nodes, satisfying);
    return 0;
}
