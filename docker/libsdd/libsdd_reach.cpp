// Problem-level witness for libsdd (Alexandre Hamez), in both flavors:
// flat DDD (sdd::conf1, binary libsdd_ddd_reach) and hierarchical SDD
// (sdd::conf2, binary libsdd_sdd_reach), each with saturation
// (M11-8, issue #167). Reads a PNML model on stdin, builds the
// reachable-state space exactly the pnmc way (MCC'2015 classic lane):
// one variable per place, m0 as a full SDD, one homomorphism per
// transition made of sdd::function(order, place, pre{w}) selectors and
// post{w} shifters composed per firing_rule.cc, then
// fixpoint(sum(...)) + rewrite (the saturation kernel of the 2008 paper),
// applied to m0. Variant "reach"; satisfactions = SDD::size(),
// nodes = sdd::tools::nodes().

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <functional>
#include <ostream>
#include <string>
#include <type_traits>
#include <vector>

#include <sdd/sdd.hh>
#include <sdd/sdd_stats.hh>
#include <sdd/tools/nodes.hh>
#include <sdd/util/hash.hh>

#include "pnml_mini.h"

// Both conf1 and conf2 use sdd::values::flat_set<unsigned int> as Values.
using flat_set = sdd::values::flat_set<unsigned int>;
using flat_set_builder = sdd::values::values_traits<flat_set>::builder;

// pnmc's pre{w}: selector, {v-w | v >= w}, empty (kills the path) otherwise.
struct pre_op {
  const unsigned int weight;

  flat_set operator()(const flat_set &val) const {
    auto b = flat_set_builder{};
    b.reserve(val.size());
    std::transform(val.lower_bound(weight), val.cend(), std::inserter(b, b.end()),
                   [this](unsigned int v) { return v - weight; });
    return b;
  }

  bool selector() const noexcept { return true; }
  bool shifter() const noexcept { return false; }

  friend bool operator==(const pre_op &lhs, const pre_op &rhs) noexcept {
    return lhs.weight == rhs.weight;
  }
  friend std::ostream &operator<<(std::ostream &os, const pre_op &p) {
    return os << "pre(" << p.weight << ")";
  }
};

// pnmc's post{w}: shifter, {v+w}.
struct post_op {
  const unsigned int weight;

  flat_set operator()(const flat_set &val) const {
    auto b = flat_set_builder{};
    b.reserve(val.size());
    std::transform(val.cbegin(), val.cend(), std::inserter(b, b.end()),
                   [this](unsigned int v) { return v + weight; });
    return b;
  }

  bool selector() const noexcept { return false; }
  bool shifter() const noexcept { return true; }

  friend bool operator==(const post_op &lhs, const post_op &rhs) noexcept {
    return lhs.weight == rhs.weight;
  }
  friend std::ostream &operator<<(std::ostream &os, const post_op &p) {
    return os << "post(" << p.weight << ")";
  }
};

namespace std {
template <> struct hash<pre_op> {
  std::size_t operator()(const pre_op &p) const noexcept {
    using namespace sdd::hash;
    return seed(3464152273)(val(p.weight));
  }
};
template <> struct hash<post_op> {
  std::size_t operator()(const post_op &p) const noexcept {
    using namespace sdd::hash;
    return seed(2564450027)(val(p.weight));
  }
};
} // namespace std

// Place index <-> order identifier (conf1 uses strings, conf2 unsigned).
inline std::string place_identifier_impl(int index, const std::string *) {
  return std::to_string(index);
}
inline unsigned int place_identifier_impl(int index, const unsigned int *) {
  return static_cast<unsigned int>(index);
}
template <typename C>
typename C::Identifier place_identifier(int index) {
  return place_identifier_impl(index, static_cast<const typename C::Identifier *>(nullptr));
}
inline int place_index_impl(const std::string &id, const std::string *) { return std::stoi(id); }
inline int place_index_impl(unsigned int id, const unsigned int *) { return static_cast<int>(id); }
template <typename C>
int place_index(const typename C::Identifier &id) {
  return place_index_impl(id, static_cast<const typename C::Identifier *>(nullptr));
}

static long rss_max_kib() {
  FILE *status = fopen("/proc/self/status", "r");
  if (!status) { fprintf(stderr, "libsdd_reach: /proc/self/status unreadable\n"); exit(2); }
  char line[256];
  long rss = -1;
  while (fgets(line, sizeof line, status)) {
    if (strncmp(line, "VmHWM:", 6) == 0) { rss = strtol(line + 6, NULL, 10); break; }
  }
  fclose(status);
  if (rss < 0) { fprintf(stderr, "libsdd_reach: VmHWM absent\n"); exit(2); }
  return rss;
}

static double now_ms() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000.0 + ts.tv_nsec / 1.0e6;
}

template <typename C>
int run(const char *charge, const char *tool_name) {
  using conf = C;
  using SDD = sdd::SDD<conf>;
  using hom = sdd::homomorphism<conf>;
  using order = sdd::order<conf>;
  using obuilder = sdd::order_builder<conf>;

  PnmlNet net;
  // Multi-valued lane: values are token counts (flat_set<unsigned>), so
  // non-1-safe models and weighted arcs are in scope - unlike the
  // boolean witnesses, which keep the strict 1-safe parse.
  if (pnml_mini_parse_multi(&net) != 0) return 1;
  const int p = (int)net.place_count;

  // Library initialization, outside the measured block. The manager lives
  // for the whole run (pnmc deliberately never destroys it).
  auto manager = sdd::init<conf>();
  const double start = now_ms();

#ifdef LIBSDD_HIERARCHICAL
  // Hierarchical order: places grouped into modules of 4, one nested
  // level per module - identical modules share their nested SDD (fold).
  constexpr int MODULE_SIZE = 4;
  obuilder ob;
  for (int base = 0; base < p; base += MODULE_SIZE) {
    obuilder sub;
    const int end = (base + MODULE_SIZE < p) ? base + MODULE_SIZE : p;
    for (int i = base; i < end; i++) sub = sub << place_identifier<conf>(i);
    ob = ob << obuilder(place_identifier<conf>(p + base / MODULE_SIZE), sub);
  }
#else
  // Flat order: one level per place.
  obuilder ob;
  for (int i = 0; i < p; i++) ob = ob << place_identifier<conf>(i);
#endif
  order ord{ob};

  // Initial marking: each place level maps to {token count} (multi-valued).
  SDD m0{ord, [&](const typename conf::Identifier &id) {
    const int index = place_index<conf>(id);
    return flat_set{(unsigned int)net.places[index].initial_marking};
  }};

  // One homomorphism per transition, pnmc firing_rule style: post arcs
  // composed first, then pre arcs, so that the pre selectors run first
  // (composition(h, f) applies f before h). Arcs sorted topmost-first
  // as in firing_rule.cc.
  std::vector<hom> operands;
  for (size_t t = 0; t < net.transition_count; t++) {
    std::vector<std::pair<long, unsigned int>> pre_arcs, post_arcs; // (place, weight)
    for (size_t a = 0; a < net.arc_count; a++) {
      if (strcmp(net.arcs[a].target, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].source);
        if (index >= 0) pre_arcs.emplace_back(index, (unsigned int)net.arcs[a].weight);
      }
      if (strcmp(net.arcs[a].source, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].target);
        if (index >= 0) post_arcs.emplace_back(index, (unsigned int)net.arcs[a].weight);
      }
    }
    auto by_position_desc = [&](const std::pair<long, unsigned int> &lhs,
                                const std::pair<long, unsigned int> &rhs) {
      return ord.node(place_identifier<conf>((int)lhs.first)).position() >
             ord.node(place_identifier<conf>((int)rhs.first)).position();
    };
    std::sort(post_arcs.begin(), post_arcs.end(), by_position_desc);
    std::sort(pre_arcs.begin(), pre_arcs.end(), by_position_desc);

    hom ht = sdd::id<conf>();
    for (const auto &arc : post_arcs)
      ht = sdd::composition(ht, sdd::function(ord, place_identifier<conf>((int)arc.first), post_op{arc.second}));
    for (const auto &arc : pre_arcs)
      ht = sdd::composition(ht, sdd::function(ord, place_identifier<conf>((int)arc.first), pre_op{arc.second}));
    operands.push_back(ht);
  }

  // The identity joins the sum: the homomorphism must be saturable, of the
  // form id + h (hanoi example), so the fixpoint accumulates visited states.
  operands.push_back(sdd::id<conf>());

  // Saturation: fixpoint over the sum of the transition homomorphisms,
  // rewritten into an in-place saturating kernel (the 2008 paper's point),
  // then applied to m0.
  hom h = sdd::fixpoint(sdd::sum(ord, operands.begin(), operands.end()));
  hom h_opt = sdd::rewrite(ord, h);
  SDD states = h_opt(ord, m0);

  const auto satisfactions = states.size(); // boost::multiprecision::cpp_int
  const auto node_count = sdd::tools::nodes<conf>(states);
  const unsigned long nodes = node_count.first + node_count.second;
  const double time_ms = now_ms() - start;
  const long rss = rss_max_kib();

  // Representation label: the flat orders run one level per place in
  // document order (4 contiguous places per philosopher = grouped);
  // the hierarchical build nests one level per 4-place module.
#if defined(LIBSDD_HIERARCHICAL)
  const char *representation = "hierarchical";
#else
  const char *representation = "grouped";
#endif
  printf("{\"tool\":\"%s\",\"variant\":\"reach\",\"representation\":\"%s\",\"charge\":\"%s\",\"parameters\":{\"p\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%s}\n",
         tool_name, representation, charge, p, time_ms, rss, nodes, satisfactions.str().c_str());
  fflush(stdout);
  sdd::stats::dump(tool_name, charge, time_ms);
  pnml_mini_free(&net);
  return 0;
}

// Tuned configurations: the library defaults preallocate large tables
// (10M-entry unique table, MB-scale caches, 16MB arena) regardless of the
// model size; sized like pnmc's own defaults (Phase 3 calibration): the pnmc-sized caches are worth 2-14x on the campaign models; RSS stays ~0.7 GiB, under the 1 GiB cap.
// Same identifiers/values as conf1/conf2, smaller tables.
struct conf1_tuned : sdd::flat_set_default_configuration {
  using Identifier = std::string;
  using Values = sdd::values::flat_set<unsigned int>;
  conf1_tuned() {
    sdd_unique_table_size = 1 << 21;
    sdd_difference_cache_size = 1 << 21;
    sdd_intersection_cache_size = 1 << 21;
    sdd_sum_cache_size = 1 << 21;
    sdd_arena_size = 1 << 24;
    hom_unique_table_size = 1 << 22;
    hom_cache_size = 1 << 22;
    flat_set_unique_table_size = 1 << 14;
  }
};
struct conf2_tuned : sdd::flat_set_default_configuration {
  using Identifier = unsigned int;
  using Values = sdd::values::flat_set<unsigned int>;
  conf2_tuned() {
    sdd_unique_table_size = 1 << 21;
    sdd_difference_cache_size = 1 << 21;
    sdd_intersection_cache_size = 1 << 21;
    sdd_sum_cache_size = 1 << 21;
    sdd_arena_size = 1 << 24;
    hom_unique_table_size = 1 << 22;
    hom_cache_size = 1 << 22;
    flat_set_unique_table_size = 1 << 14;
  }
};

int main(int argc, char **argv) {
  const char *charge = argc > 1 ? argv[1] : "stdin";
#if defined(LIBSDD_FLAT)
  return run<conf1_tuned>(charge, "libsdd-ddd");
#elif defined(LIBSDD_HIERARCHICAL)
  return run<conf2_tuned>(charge, "libsdd-hsdd");
#else
  return run<conf2_tuned>(charge, "libsdd-sdd");
#endif
}
