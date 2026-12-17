// Problem-level witness for libDDD (Couvreur/Thierry-Mieg), native DDD
// homomorphism + fixpoint pattern (M11-8, issue #167, brief MCC StateSpace):
// reads a PNML model on stdin, one variable per place, one StrongHom per
// transition (phi tests the precondition on the arc value, then rewrites
// val -> val - pre + post), relation = union of the homs, reach =
// fixpoint(id + relation), states = reach(m0). Variant "reach";
// satisfactions = DDD::nbStates(), nodes = DDD::size().

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <map>
#include <set>
#include <vector>

#include "ddd/DDD.h"
#include "ddd/Hom.h"
#include "ddd/init.hh"

#include "pnml_mini.h"

using namespace ddd;

/* Capacity of the /proc/self/status line buffer. */
#define STATUS_LINE_CAPACITY 256
/* Prefix of the peak-RSS line in /proc/self/status, and its length. */
#define VMHWM_PREFIX "VmHWM:"
#define VMHWM_PREFIX_LENGTH 6
/* Seconds-to-milliseconds and nanoseconds-to-milliseconds factors. */
#define MILLIS_PER_SECOND 1000.0
#define NANOS_PER_MILLI 1.0e6
/* Hash primes of the pre/post weight maps. */
#define HASH_PRIME_PRE 31
#define HASH_PRIME_POST 17

// One transition as an inductive homomorphism: pre_ and post_ map a place
// variable to its arc weight. phi(vr, val) kills the path when the marking
// is below the pre weight (enabledness tested on the original value, never
// on a net delta), otherwise rewrites the arc value to val - pre + post.
class TransitionHom : public StrongHom {
  std::map<int, int> pre_;
  std::map<int, int> post_;

public:
  TransitionHom(std::map<int, int> pre, std::map<int, int> post)
      : pre_(std::move(pre)), post_(std::move(post)) {}

  GDDD phiOne() const override { return GDDD::one; }

  GHom phi(int vr, int val) const override {
    const auto pre_entry = pre_.find(vr);
    const auto post_entry = post_.find(vr);
    if (pre_entry == pre_.end() && post_entry == post_.end())
      return GHom(vr, val, this); // untouched place: keep the arc, go below
    const int pre_weight = pre_entry == pre_.end() ? 0 : pre_entry->second;
    if (val < pre_weight)
      return GDDD::null; // not enough tokens: path killed
    const int post_weight = post_entry == post_.end() ? 0 : post_entry->second;
    return GHom(vr, val - pre_weight + post_weight, this);
  }

  size_t hash() const override {
    size_t hash_value = 0;
    for (const auto &entry : pre_)
      hash_value ^= (size_t)entry.first * HASH_PRIME_PRE + (size_t)entry.second;
    for (const auto &entry : post_)
      hash_value ^= (size_t)entry.first * HASH_PRIME_POST + (size_t)entry.second;
    return hash_value;
  }
  bool operator==(const StrongHom &other) const override {
    const TransitionHom *o = dynamic_cast<const TransitionHom *>(&other);
    return o && o->pre_ == pre_ && o->post_ == post_;
  }
  StrongHom *clone() const override { return new TransitionHom(pre_, post_); }
  void print(std::ostream &os) const override { os << "TransitionHom"; }
};

static long rss_max_kib() {
  FILE *status = fopen("/proc/self/status", "r");
  if (!status) { fprintf(stderr, "libddd_reach: /proc/self/status unreadable\n"); exit(2); }
  char line[STATUS_LINE_CAPACITY];
  long rss = -1;
  while (fgets(line, sizeof line, status)) {
    if (strncmp(line, VMHWM_PREFIX, VMHWM_PREFIX_LENGTH) == 0) {
      rss = strtol(line + VMHWM_PREFIX_LENGTH, NULL, 10);
      break;
    }
  }
  fclose(status);
  if (rss < 0) { fprintf(stderr, "libddd_reach: VmHWM absent\n"); exit(2); }
  return rss;
}

static double now_ms() {
  struct timespec timestamp;
  clock_gettime(CLOCK_MONOTONIC, &timestamp);
  return timestamp.tv_sec * MILLIS_PER_SECOND + timestamp.tv_nsec / NANOS_PER_MILLI;
}

int main(int argc, char **argv) {
  const char *charge = argc > 1 ? argv[1] : "stdin";
  PnmlNet net;
  const int parse_status = pnml_mini_parse(&net);
  if (parse_status != 0) {
    fprintf(stderr, "libddd_reach: PNML parse failed (error %d)\n", parse_status);
    return 1;
  }
  const int place_count = (int)net.place_count;

  // Library initialization, outside the measured block.
  d3::init library_init;
  const double start = now_ms();

  // Initial marking: a full path, one arc per place variable.
  DDD m0 = DDD::one;
  for (int i = place_count - 1; i >= 0; i--)
    m0 = DDD(i, net.places[i].initial_marking ? 1 : 0, m0);

  // One homomorphism per transition. The reusable homs live in Hom
  // (reference-counted); GHom::add takes the raw set.
  std::set<GHom> raw;
  std::vector<Hom> keep_alive;
  for (size_t t = 0; t < net.transition_count; t++) {
    std::map<int, int> pre, post;
    for (size_t a = 0; a < net.arc_count; a++) {
      if (strcmp(net.arcs[a].target, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].source);
        if (index >= 0) pre[(int)index] += 1;
      }
      if (strcmp(net.arcs[a].source, net.transitions[t].id) == 0) {
        long index = pnml_mini_place_index(&net, net.arcs[a].target);
        if (index >= 0) post[(int)index] += 1;
      }
    }
    keep_alive.push_back(Hom(TransitionHom(pre, post)));
    raw.insert(GHom(TransitionHom(pre, post)));
  }

  // Reach = fixpoint(id + sum of the transition homs), applied to m0.
  Hom reach = Hom(fixpoint(GHom::id + GHom::add(raw)));
  DDD states = reach(m0);

  const long double satisfactions = states.nbStates();
  const unsigned long nodes = states.size();
  const double time_ms = now_ms() - start;
  const long rss = rss_max_kib();

  printf("{\"tool\":\"libddd\",\"variant\":\"reach\",\"charge\":\"%s\",\"parameters\":{\"places\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%.0Lf}\n",
         charge, place_count, time_ms, rss, nodes, satisfactions);
  fflush(stdout);
  pnml_mini_free(&net);
  return 0;
}
