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
    const auto pit = pre_.find(vr);
    const auto oit = post_.find(vr);
    if (pit == pre_.end() && oit == post_.end())
      return GHom(vr, val, this); // untouched place: keep the arc, go below
    const int w = pit == pre_.end() ? 0 : pit->second;
    if (val < w)
      return GDDD::null; // not enough tokens: path killed
    const int prod = oit == post_.end() ? 0 : oit->second;
    return GHom(vr, val - w + prod, this);
  }

  size_t hash() const override {
    size_t h = 0;
    for (const auto &kv : pre_) h ^= (size_t)kv.first * 31 + (size_t)kv.second;
    for (const auto &kv : post_) h ^= (size_t)kv.first * 17 + (size_t)kv.second;
    return h;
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
  char line[256];
  long rss = -1;
  while (fgets(line, sizeof line, status)) {
    if (strncmp(line, "VmHWM:", 6) == 0) { rss = strtol(line + 6, NULL, 10); break; }
  }
  fclose(status);
  if (rss < 0) { fprintf(stderr, "libddd_reach: VmHWM absent\n"); exit(2); }
  return rss;
}

static double now_ms() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000.0 + ts.tv_nsec / 1.0e6;
}

int main(int argc, char **argv) {
  const char *charge = argc > 1 ? argv[1] : "stdin";
  PnmlNet net;
  if (pnml_mini_parse(&net) != 0) return 1;
  const int p = (int)net.place_count;

  // Library initialization, outside the measured block.
  d3::init library_init;
  const double start = now_ms();

  // Initial marking: a full path, one arc per place variable.
  DDD m0 = DDD::one;
  for (int i = p - 1; i >= 0; i--)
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

  printf("{\"tool\":\"libddd\",\"variant\":\"reach\",\"representation\":\"flat\",\"charge\":\"%s\",\"parameters\":{\"p\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%.0Lf}\n",
         charge, p, time_ms, rss, nodes, satisfactions);
  fflush(stdout);
  pnml_mini_free(&net);
  return 0;
}
