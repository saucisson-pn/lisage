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

/* Hash seeds of the pre/post operators. */
#define HASH_SEED_PRE 3464152273u
#define HASH_SEED_POST 2564450027u
/* Capacity of the /proc/self/status line buffer. */
#define STATUS_LINE_CAPACITY 256
/* Prefix of the peak-RSS line in /proc/self/status, and its length. */
#define VMHWM_PREFIX "VmHWM:"
#define VMHWM_PREFIX_LENGTH 6
/* Seconds-to-milliseconds and nanoseconds-to-milliseconds factors. */
#define MILLIS_PER_SECOND 1000.0
#define NANOS_PER_MILLI 1.0e6
/* Exit code of a configuration failure. */
#define EXIT_CONFIG_ERROR 2

// Both conf1 and conf2 use sdd::values::flat_set<unsigned int> as Values.
using flat_set = sdd::values::flat_set<unsigned int>;
using flat_set_builder = sdd::values::values_traits<flat_set>::builder;

// pnmc's pre{w}: selector, {v-w | v >= w}, empty (kills the path) otherwise.
struct pre_op {
  const unsigned int weight;

  flat_set operator()(const flat_set &val) const {
    auto builder = flat_set_builder{};
    builder.reserve(val.size());
    std::transform(val.lower_bound(weight), val.cend(), std::inserter(builder, builder.end()),
                   [this](unsigned int v) { return v - weight; });
    return builder;
  }

  bool selector() const noexcept { return true; }
  bool shifter() const noexcept { return false; }

  friend bool operator==(const pre_op &lhs, const pre_op &rhs) noexcept {
    return lhs.weight == rhs.weight;
  }
  friend std::ostream &operator<<(std::ostream &os, const pre_op &operation) {
    return os << "pre(" << operation.weight << ")";
  }
};

// pnmc's post{w}: shifter, {v+w}.
struct post_op {
  const unsigned int weight;

  flat_set operator()(const flat_set &val) const {
    auto builder = flat_set_builder{};
    builder.reserve(val.size());
    std::transform(val.cbegin(), val.cend(), std::inserter(builder, builder.end()),
                   [this](unsigned int v) { return v + weight; });
    return builder;
  }

  bool selector() const noexcept { return false; }
  bool shifter() const noexcept { return true; }

  friend bool operator==(const post_op &lhs, const post_op &rhs) noexcept {
    return lhs.weight == rhs.weight;
  }
  friend std::ostream &operator<<(std::ostream &os, const post_op &operation) {
    return os << "post(" << operation.weight << ")";
  }
};

namespace std {
template <> struct hash<pre_op> {
  std::size_t operator()(const pre_op &operation) const noexcept {
    using namespace sdd::hash;
    return seed(HASH_SEED_PRE)(val(operation.weight));
  }
};
template <> struct hash<post_op> {
  std::size_t operator()(const post_op &operation) const noexcept {
    using namespace sdd::hash;
    return seed(HASH_SEED_POST)(val(operation.weight));
  }
};
} // namespace std

/* Tuned table sizes: the library defaults preallocate large tables
 * (10M-entry unique table, MB-scale caches, 16MB arena) regardless of
 * the model size; the reach models of the campaign need a fraction of
 * that. Same identifiers/values as the default configurations, smaller
 * tables. */
#define TUNED_UNIQUE_TABLE_SIZE (1 << 16)
#define TUNED_DIFFERENCE_CACHE_SIZE (1 << 14)
#define TUNED_INTERSECTION_CACHE_SIZE (1 << 14)
#define TUNED_SUM_CACHE_SIZE (1 << 14)
#define TUNED_ARENA_SIZE (1 << 20)
#define TUNED_HOM_UNIQUE_TABLE_SIZE (1 << 14)
#define TUNED_HOM_CACHE_SIZE (1 << 14)
#define TUNED_FLAT_SET_UNIQUE_TABLE_SIZE (1 << 10)

/* Tuned flat-DDD configuration (libsdd_ddd_reach). */
struct flat_tuned_configuration : sdd::flat_set_default_configuration {
  using Identifier = std::string;
  using Values = sdd::values::flat_set<unsigned int>;
  flat_tuned_configuration() {
    sdd_unique_table_size = TUNED_UNIQUE_TABLE_SIZE;
    sdd_difference_cache_size = TUNED_DIFFERENCE_CACHE_SIZE;
    sdd_intersection_cache_size = TUNED_INTERSECTION_CACHE_SIZE;
    sdd_sum_cache_size = TUNED_SUM_CACHE_SIZE;
    sdd_arena_size = TUNED_ARENA_SIZE;
    hom_unique_table_size = TUNED_HOM_UNIQUE_TABLE_SIZE;
    hom_cache_size = TUNED_HOM_CACHE_SIZE;
    flat_set_unique_table_size = TUNED_FLAT_SET_UNIQUE_TABLE_SIZE;
  }
};

/* Tuned hierarchical-SDD configuration (libsdd_sdd_reach). */
struct hierarchical_tuned_configuration : sdd::flat_set_default_configuration {
  using Identifier = unsigned int;
  using Values = sdd::values::flat_set<unsigned int>;
  hierarchical_tuned_configuration() {
    sdd_unique_table_size = TUNED_UNIQUE_TABLE_SIZE;
    sdd_difference_cache_size = TUNED_DIFFERENCE_CACHE_SIZE;
    sdd_intersection_cache_size = TUNED_INTERSECTION_CACHE_SIZE;
    sdd_sum_cache_size = TUNED_SUM_CACHE_SIZE;
    sdd_arena_size = TUNED_ARENA_SIZE;
    hom_unique_table_size = TUNED_HOM_UNIQUE_TABLE_SIZE;
    hom_cache_size = TUNED_HOM_CACHE_SIZE;
    flat_set_unique_table_size = TUNED_FLAT_SET_UNIQUE_TABLE_SIZE;
  }
};

// Place index <-> order identifier (flat uses strings, hierarchical unsigned).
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
  if (!status) { fprintf(stderr, "libsdd_reach: /proc/self/status unreadable\n"); exit(EXIT_CONFIG_ERROR); }
  char line[STATUS_LINE_CAPACITY];
  long rss = -1;
  while (fgets(line, sizeof line, status)) {
    if (strncmp(line, VMHWM_PREFIX, VMHWM_PREFIX_LENGTH) == 0) {
      rss = strtol(line + VMHWM_PREFIX_LENGTH, NULL, 10);
      break;
    }
  }
  fclose(status);
  if (rss < 0) { fprintf(stderr, "libsdd_reach: VmHWM absent\n"); exit(EXIT_CONFIG_ERROR); }
  return rss;
}

static double now_ms() {
  struct timespec timestamp;
  clock_gettime(CLOCK_MONOTONIC, &timestamp);
  return timestamp.tv_sec * MILLIS_PER_SECOND + timestamp.tv_nsec / NANOS_PER_MILLI;
}

template <typename C>
int run(const char *charge, const char *tool_name) {
  using configuration = C;
  using SDD = sdd::SDD<configuration>;
  using homomorphism = sdd::homomorphism<configuration>;
  using order = sdd::order<configuration>;
  using order_builder = sdd::order_builder<configuration>;

  PnmlNet net;
  const int parse_status = pnml_mini_parse(&net);
  if (parse_status != 0) {
    fprintf(stderr, "libsdd_reach: PNML parse failed (error %d)\n", parse_status);
    return 1;
  }
  const int place_count = (int)net.place_count;

  // Library initialization, outside the measured block. The manager lives
  // for the whole run (pnmc deliberately never destroys it).
  auto manager = sdd::init<configuration>();
  const double start = now_ms();

#ifdef LIBSDD_HIERARCHICAL
  // Hierarchical order: places grouped into modules of MODULE_SIZE,
  // one nested level per module - identical modules share their nested
  // SDD (the fold).
  constexpr int MODULE_SIZE = 4;
  order_builder builder;
  for (int base = 0; base < place_count; base += MODULE_SIZE) {
    order_builder module;
    const int end = (base + MODULE_SIZE < place_count) ? base + MODULE_SIZE : place_count;
    for (int i = base; i < end; i++) module = module << place_identifier<configuration>(i);
    builder = builder << order_builder(place_identifier<configuration>(place_count + base / MODULE_SIZE), module);
  }
#else
  // Flat order: one level per place.
  order_builder builder;
  for (int i = 0; i < place_count; i++) builder = builder << place_identifier<configuration>(i);
#endif
  order variable_order{builder};

  // Initial marking: each place level maps to {marking}.
  SDD m0{variable_order, [&](const typename configuration::Identifier &id) {
    const int index = place_index<configuration>(id);
    return flat_set{(unsigned int)(net.places[index].initial_marking ? 1 : 0)};
  }};

  // One homomorphism per transition, pnmc firing_rule style: post arcs
  // composed first, then pre arcs, so that the pre selectors run first
  // (composition(h, f) applies f before h). Arcs sorted topmost-first
  // as in firing_rule.cc.
  std::vector<homomorphism> operands;
  for (size_t t = 0; t < net.transition_count; t++) {
    std::vector<std::pair<long, unsigned int>> pre_arcs, post_arcs; // (place, weight)
    for (size_t a = 0; a < net.arc_count; a++) {
      if (strcmp(net.arcs[a].target, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].source);
        if (index >= 0) pre_arcs.emplace_back(index, 1u);
      }
      if (strcmp(net.arcs[a].source, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].target);
        if (index >= 0) post_arcs.emplace_back(index, 1u);
      }
    }
    auto by_position_desc = [&](const std::pair<long, unsigned int> &lhs,
                                const std::pair<long, unsigned int> &rhs) {
      return variable_order.node(place_identifier<configuration>((int)lhs.first)).position() >
             variable_order.node(place_identifier<configuration>((int)rhs.first)).position();
    };
    std::sort(post_arcs.begin(), post_arcs.end(), by_position_desc);
    std::sort(pre_arcs.begin(), pre_arcs.end(), by_position_desc);

    homomorphism transition_hom = sdd::id<configuration>();
    for (const auto &arc : post_arcs)
      transition_hom = sdd::composition(transition_hom, sdd::function(variable_order, place_identifier<configuration>((int)arc.first), post_op{arc.second}));
    for (const auto &arc : pre_arcs)
      transition_hom = sdd::composition(transition_hom, sdd::function(variable_order, place_identifier<configuration>((int)arc.first), pre_op{arc.second}));
    operands.push_back(transition_hom);
  }

  // The identity joins the sum: the homomorphism must be saturable, of the
  // form id + h (hanoi example), so the fixpoint accumulates visited states.
  operands.push_back(sdd::id<configuration>());

  // Saturation: fixpoint over the sum of the transition homomorphisms,
  // rewritten into an in-place saturating kernel (the 2008 paper's point),
  // then applied to m0.
  homomorphism saturating = sdd::fixpoint(sdd::sum(variable_order, operands.begin(), operands.end()));
  homomorphism rewritten = sdd::rewrite(variable_order, saturating);
  SDD states = rewritten(variable_order, m0);

  const auto satisfactions = states.size(); // boost::multiprecision::cpp_int
  const auto node_count = sdd::tools::nodes<configuration>(states);
  const unsigned long nodes = node_count.first + node_count.second;
  const double time_ms = now_ms() - start;
  const long rss = rss_max_kib();

  printf("{\"tool\":\"%s\",\"variant\":\"reach\",\"charge\":\"%s\",\"parameters\":{\"places\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%s}\n",
         tool_name, charge, place_count, time_ms, rss, nodes, satisfactions.str().c_str());
  fflush(stdout);
  sdd::stats::dump(tool_name, charge, time_ms);
  pnml_mini_free(&net);
  return 0;
}

int main(int argc, char **argv) {
  const char *charge = argc > 1 ? argv[1] : "stdin";
#if defined(LIBSDD_FLAT)
  return run<flat_tuned_configuration>(charge, "libsdd-ddd");
#elif defined(LIBSDD_HIERARCHICAL)
  return run<hierarchical_tuned_configuration>(charge, "libsdd-hsdd");
#else
  return run<hierarchical_tuned_configuration>(charge, "libsdd-sdd");
#endif
}
