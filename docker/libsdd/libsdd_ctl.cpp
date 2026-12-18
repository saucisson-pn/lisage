// CTL reachability witness for libsdd (iteration 5 follow-up): evaluates
// EF p (and EF(p & q)) over the reachable-state space of a P/T net,
// multi-valued like libsdd_reach (token counts as flat_set values, arc
// weights honored). Reads a PNML model on stdin.
//
//   libsdd_ctl <charge> <placeA> [<placeB>]
//
// EF is the CTL reachability operator: Z0 = R ∩ {placeA marked} (a
// single-level selector homomorphism applied to R), then the least
// fixpoint of Z -> Z + EX Z, where EX is the sum of the transposed
// transition homomorphisms (predecessor relation). The result is
// intersected back with R and counted exactly. One JSON line on stdout.

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <functional>
#include <ostream>
#include <string>
#include <vector>

#include <sdd/sdd.hh>
#include <sdd/tools/nodes.hh>
#include <sdd/util/hash.hh>

#include "pnml_mini.h"

using flat_set = sdd::values::flat_set<unsigned int>;
using flat_set_builder = sdd::values::values_traits<flat_set>::builder;

// pre{w} / post{w} as in libsdd_reach (pnmc firing_rule style).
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
  friend bool operator==(const pre_op &l, const pre_op &r) noexcept { return l.weight == r.weight; }
};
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
  friend bool operator==(const post_op &l, const post_op &r) noexcept { return l.weight == r.weight; }
};

// Atomic proposition "place holds at least one token": a selector that
// keeps values >= 1 unchanged and kills the path on 0. Applied as a
// single-level homomorphism to R it yields R ∩ {place marked}.
struct marked_op {
  flat_set operator()(const flat_set &val) const {
    auto b = flat_set_builder{};
    b.reserve(val.size());
    std::transform(val.lower_bound(1), val.cend(), std::inserter(b, b.end()),
                   [](unsigned int v) { return v; });
    return b;
  }
  bool selector() const noexcept { return true; }
  bool shifter() const noexcept { return false; }
  friend bool operator==(const marked_op &, const marked_op &) noexcept { return true; }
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
template <> struct hash<marked_op> {
  std::size_t operator()(const marked_op &) const noexcept {
    using namespace sdd::hash;
    return seed(1234567)(val(1u));
  }
};
} // namespace std

inline std::string place_identifier_impl(int index, const std::string *) { return std::to_string(index); }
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

static double now_ms() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000.0 + ts.tv_nsec / 1.0e6;
}

static long rss_max_kib() {
  FILE *status = fopen("/proc/self/status", "r");
  if (!status) return -1;
  char line[256];
  long rss = -1;
  while (fgets(line, sizeof line, status)) {
    if (strncmp(line, "VmHWM:", 6) == 0) { rss = strtol(line + 6, NULL, 10); break; }
  }
  fclose(status);
  return rss;
}

template <typename C>
int run(const char *charge, const char *tool_name, const char *place_a, const char *place_b) {
  using conf = C;
  using SDD = sdd::SDD<conf>;
  using hom = sdd::homomorphism<conf>;
  using order = sdd::order<conf>;
  using obuilder = sdd::order_builder<conf>;

  PnmlNet net;
  if (pnml_mini_parse_multi(&net) != 0) return 1;
  const int p = (int)net.place_count;
  const long index_a = pnml_mini_place_index(&net, place_a);
  if (index_a < 0) { fprintf(stderr, "libsdd_ctl: unknown place %s\n", place_a); return 2; }
  const long index_b = place_b ? pnml_mini_place_index(&net, place_b) : -1;
  if (place_b && index_b < 0) { fprintf(stderr, "libsdd_ctl: unknown place %s\n", place_b); return 2; }

  auto manager = sdd::init<conf>();

#ifdef LIBSDD_HIERARCHICAL
  constexpr int MODULE_SIZE = 4;
  obuilder ob;
  for (int base = 0; base < p; base += MODULE_SIZE) {
    obuilder sub;
    const int end = (base + MODULE_SIZE < p) ? base + MODULE_SIZE : p;
    for (int i = base; i < end; i++) sub = sub << place_identifier<conf>(i);
    ob = ob << obuilder(place_identifier<conf>(p + base / MODULE_SIZE), sub);
  }
#else
  obuilder ob;
  for (int i = 0; i < p; i++) ob = ob << place_identifier<conf>(i);
#endif
  order ord{ob};

  SDD m0{ord, [&](const typename conf::Identifier &id) {
    const int index = place_index<conf>(id);
    return flat_set{(unsigned int)net.places[index].initial_marking};
  }};

  // Full firing homomorphisms (for R) and transposed ones (for EX):
  // the reverse of a firing swaps the arc roles - a pre arc (consume w)
  // becomes a post_op{w} shifter (give back w), a post arc (produce w)
  // becomes a pre_op{w} selector (require w). EX = sum of the reverses.
  std::vector<hom> full, reverse;
  for (size_t t = 0; t < net.transition_count; t++) {
    std::vector<std::pair<long, unsigned int>> pre_arcs, post_arcs;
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
    auto by_position_desc = [&](const std::pair<long, unsigned int> &l,
                                const std::pair<long, unsigned int> &r) {
      return ord.node(place_identifier<conf>((int)l.first)).position() >
             ord.node(place_identifier<conf>((int)r.first)).position();
    };
    std::sort(post_arcs.begin(), post_arcs.end(), by_position_desc);
    std::sort(pre_arcs.begin(), pre_arcs.end(), by_position_desc);
    hom ht = sdd::id<conf>();
    hom hr = sdd::id<conf>();
    for (const auto &arc : post_arcs) {
      auto f = sdd::function(ord, place_identifier<conf>((int)arc.first), post_op{arc.second});
      ht = sdd::composition(ht, f);
      hr = sdd::composition(hr, sdd::function(ord, place_identifier<conf>((int)arc.first), pre_op{arc.second}));
    }
    for (const auto &arc : pre_arcs) {
      auto f = sdd::function(ord, place_identifier<conf>((int)arc.first), pre_op{arc.second});
      ht = sdd::composition(ht, f);
      hr = sdd::composition(hr, sdd::function(ord, place_identifier<conf>((int)arc.first), post_op{arc.second}));
    }
    full.push_back(ht);
    reverse.push_back(hr);
  }
  full.push_back(sdd::id<conf>());

  // Reachable set R (saturation, as in libsdd_reach).
  const double t0 = now_ms();
  hom h = sdd::fixpoint(sdd::sum(ord, full.begin(), full.end()));
  hom h_opt = sdd::rewrite(ord, h);
  SDD states = h_opt(ord, m0);
  const double build_ms = now_ms() - t0;
  const auto count_R = states.size();

  // EX: predecessor relation = sum of the transposed homomorphisms.
  hom ex = sdd::sum(ord, reverse.begin(), reverse.end());
  std::vector<hom> ef_operands{ex, sdd::id<conf>()};
  hom h_ef = sdd::rewrite(ord, sdd::fixpoint(sdd::sum(ord, ef_operands.begin(), ef_operands.end())));

  const double t1 = now_ms();
  // EF(placeA marked).
  hom h_mark_a = sdd::function(ord, place_identifier<conf>((int)index_a), marked_op{});
  SDD z0 = h_mark_a(ord, states);
  SDD ef_a = h_ef(ord, z0);
  SDD ef_a_in_r = ef_a & states;
  const auto count_ef_a = ef_a_in_r.size();

  // EF(placeA and placeB marked), when placeB is given.
  std::string count_ef_ab = "null";
  if (place_b) {
    hom h_mark_b = sdd::function(ord, place_identifier<conf>((int)index_b), marked_op{});
    SDD z0b = h_mark_a(ord, states) & h_mark_b(ord, states);
    SDD ef_ab = h_ef(ord, z0b) & states;
    count_ef_ab = ef_ab.size().str();
  }
  const double ctl_ms = now_ms() - t1;

  const auto node_count = sdd::tools::nodes<conf>(states);
  const unsigned long nodes = node_count.first + node_count.second;
  printf("{\"tool\":\"%s\",\"ctl\":\"EF\",\"charge\":\"%s\",\"placeA\":\"%s\",\"placeB\":\"%s\",\
\"build_ms\":%.3f,\"ctl_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\
\"satisfactions_R\":%s,\"satisfactions_EF_A_in_R\":%s,\"satisfactions_EF_AB_in_R\":%s}\n",
         tool_name, charge, place_a, place_b ? place_b : "",
         build_ms, ctl_ms, rss_max_kib(), nodes,
         count_R.str().c_str(), count_ef_a.str().c_str(), count_ef_ab.c_str());
  fflush(stdout);
  pnml_mini_free(&net);
  return 0;
}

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
  if (argc < 3) {
    fprintf(stderr, "usage: libsdd_ctl <charge> <placeA> [<placeB>]\n");
    return 2;
  }
  const char *charge = argv[1];
  const char *place_a = argv[2];
  const char *place_b = argc > 3 ? argv[3] : nullptr;
#if defined(LIBSDD_FLAT)
  return run<conf1_tuned>(charge, "libsdd-ddd-ctl", place_a, place_b);
#elif defined(LIBSDD_HIERARCHICAL)
  return run<conf2_tuned>(charge, "libsdd-hsdd-ctl", place_a, place_b);
#else
  return run<conf2_tuned>(charge, "libsdd-sdd-ctl", place_a, place_b);
#endif
}
