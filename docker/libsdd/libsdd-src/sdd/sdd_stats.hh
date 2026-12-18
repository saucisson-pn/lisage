// Instrumentation for the operation trace export (M11-8, issue #167):
// per-operation counters (calls, nodes touched), dumped as one JSON line
// on stderr when LIBSDD_STATS=1. Lightweight atomic increments only - no
// per-node clock reads. Not part of upstream libsdd.
#pragma once

#include <atomic>
#include <cstdio>
#include <cstdlib>

namespace sdd { namespace stats {

struct OpStats {
  std::atomic<unsigned long long> calls{0};
  std::atomic<unsigned long long> nodes{0};
};

inline OpStats &sum_stats() { static OpStats s; return s; }
inline OpStats &apply_stats() { static OpStats s; return s; }
inline OpStats &fixpoint_stats() { static OpStats s; return s; }
inline OpStats &rewrite_stats() { static OpStats s; return s; }
inline OpStats &intern_stats() { static OpStats s; return s; }

inline bool enabled() { static const bool on = std::getenv("LIBSDD_STATS") != nullptr; return on; }

inline void dump(const char *tool, const char *charge, double total_ms) {
  if (!enabled()) return;
  fprintf(stderr, "{\"tool\":\"%s\",\"charge\":\"%s\",\"total_ms\":%.3f,\"ops\":[", tool, charge, total_ms);
  auto line = [](const char *op, const OpStats &s, bool last) {
    fprintf(stderr, "{\"op\":\"%s\",\"calls\":%llu,\"nodes\":%llu}%s",
            op, s.calls.load(), s.nodes.load(), last ? "" : ",");
  };
  line("sum", sum_stats(), false);
  line("apply", apply_stats(), false);
  line("fixpoint_round", fixpoint_stats(), false);
  line("rewrite", rewrite_stats(), false);
  line("intern", intern_stats(), true);
  fprintf(stderr, "]}\n");
}

}} // namespace sdd::stats
