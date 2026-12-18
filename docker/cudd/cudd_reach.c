#include <stdio.h>
#include <stdlib.h>
#include <stddef.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include <cudd.h>

#include "pnml_mini.h"

/*
 * Problem-level witness for CUDD (M11-8, issue #167): reads a 1-safe
 * PNML model on stdin, computes the reachable-state space by symbolic
 * fixpoint over the Boolean transition relation (relation product with
 * existential abstraction of the current-marking variables), and
 * writes one JSON line of the confrontation protocol with variant
 * "reach". The cross-check constant is satisfactions = the number of
 * reachable markings; nodes (distinct node/complement pairs of the
 * reachable-set BDD) is tool-specific.
 *
 * Variables: 2p BDD variables, x_0..x_{p-1} = current marking,
 * x_p..x_{2p-1} = next marking (same convention as the construction
 * lane: bit l = place l).
 */

/* Initial slot count of the seen set, doubled on growth. */
#define SEEN_INITIAL_SLOTS 16
/* Minimum entry count the seen set is sized for. */
#define SEEN_MINIMUM_ENTRIES 1024

static unsigned long long *seen_set = NULL;
static unsigned long seen_size = 0;
static unsigned long seen_count = 0;
static const unsigned long long HASH_MULTIPLIER = 0x9E3779B97F4A7C15ULL;

static void seen_init(unsigned long minimum_size) {
    seen_size = SEEN_INITIAL_SLOTS;
    while (seen_size < minimum_size * 2) seen_size <<= 1;
    seen_set = (unsigned long long *)calloc(seen_size, sizeof(unsigned long long));
    if (!seen_set) { fprintf(stderr, "cudd_reach: seen set allocation failed\n"); exit(2); }
}

static void seen_rehash(unsigned long new_size) {
    unsigned long long *previous = seen_set;
    unsigned long previous_size = seen_size;
    seen_set = (unsigned long long *)calloc(new_size, sizeof(unsigned long long));
    if (!seen_set) { fprintf(stderr, "cudd_reach: seen set rehash failed\n"); exit(2); }
    seen_size = new_size;
    for (unsigned long i = 0; i < previous_size; i++) {
        unsigned long long entry = previous[i];
        if (entry == 0) continue;
        unsigned long long key = entry - 1;
        unsigned long slot = (unsigned long)((key * HASH_MULTIPLIER) >> (64 - __builtin_ctzll(new_size)));
        while (seen_set[slot] != 0) slot = (slot + 1) & (new_size - 1);
        seen_set[slot] = entry;
    }
    free(previous);
}

static int mark_pair(DdNode *node, int complement) {
    unsigned long long key = ((unsigned long long)(uintptr_t)node << 1) | (unsigned long long)complement;
    if ((seen_count + 1) * 2 > seen_size) seen_rehash(seen_size * 2);
    unsigned long mask = seen_size - 1;
    unsigned long slot = (unsigned long)((key * HASH_MULTIPLIER) >> (64 - __builtin_ctzll(seen_size)));
    for (;;) {
        unsigned long long entry = seen_set[slot & mask];
        if (entry == 0) {
            seen_set[slot & mask] = key + 1;
            seen_count++;
            return 1;
        }
        if (entry == key + 1) return 0;
        slot++;
    }
}

static void count_pairs(DdNode *f) {
    DdNode *regular = Cudd_Regular(f);
    int complement = Cudd_IsComplement(f);
    if (!mark_pair(regular, complement)) return;
    if (Cudd_IsConstant(regular)) return;
    DdNode *then_child = Cudd_T(regular);
    DdNode *else_child = Cudd_E(regular);
    if (complement) {
        count_pairs(Cudd_Not(then_child));
        count_pairs(Cudd_Not(else_child));
    } else {
        count_pairs(then_child);
        count_pairs(else_child);
    }
}

static long rss_max_kib(void) {
    FILE *status = fopen("/proc/self/status", "r");
    if (!status) { fprintf(stderr, "cudd_reach: /proc/self/status unreadable\n"); exit(2); }
    char line[256];
    long rss = -1;
    while (fgets(line, sizeof line, status)) {
        if (strncmp(line, "VmHWM:", 6) == 0) {
            rss = strtol(line + 6, NULL, 10);
            break;
        }
    }
    fclose(status);
    if (rss < 0) { fprintf(stderr, "cudd_reach: VmHWM absent\n"); exit(2); }
    return rss;
}

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000.0 + ts.tv_nsec / 1.0e6;
}

static int environment_slots(const char *name, int fallback) {
    const char *raw = getenv(name);
    if (raw == NULL) return fallback;
    int value = atoi(raw);
    return value > 0 ? value : fallback;
}

/* BDD of next_i = (x_i AND NOT pre) OR post, with pre/post constants. */
static DdNode *next_place(DdManager *m, DdNode *x, int pre, int post) {
    DdNode *one = Cudd_ReadOne(m);
    DdNode *pre_const = pre ? one : Cudd_Not(one);
    DdNode *post_const = post ? one : Cudd_Not(one);
    DdNode *kept = Cudd_bddAnd(m, x, Cudd_Not(pre_const));
    return Cudd_bddOr(m, kept, post_const);
}


/* Pre/post masks of one transition over the place bits. */
static void transition_masks(const PnmlNet *net, size_t transition_index,
                             unsigned long *pre_mask, unsigned long *post_mask) {
    *pre_mask = 0;
    *post_mask = 0;
    for (size_t a = 0; a < net->arc_count; a++) {
        if (strcmp(net->arcs[a].target, net->transitions[transition_index].id) != 0) continue;
        long index = pnml_mini_place_index(net, net->arcs[a].source);
        if (index < 0) continue;
        *pre_mask |= 1UL << index;
    }
    for (size_t a = 0; a < net->arc_count; a++) {
        if (strcmp(net->arcs[a].source, net->transitions[transition_index].id) != 0) continue;
        long index = pnml_mini_place_index(net, net->arcs[a].target);
        if (index < 0) continue;
        *post_mask |= 1UL << index;
    }
}

/* Conjunction of one transition: enabledness literals on the current
 * variables and the next-state equations x'_i <-> next_i. Returns a
 * referenced node. */
static DdNode *transition_relation(DdManager *manager, DdNode **vars, int place_count,
                                   unsigned long pre_mask, unsigned long post_mask) {
    DdNode *one = Cudd_ReadOne(manager);
    DdNode *enabled = one;
    Cudd_Ref(enabled);
    for (int i = 0; i < place_count; i++) {
        if ((pre_mask >> i) & 1) {
            DdNode *next = Cudd_bddAnd(manager, enabled, vars[i]);
            Cudd_Ref(next);
            Cudd_RecursiveDeref(manager, enabled);
            enabled = next;
        }
    }
    DdNode *conjunction = enabled;
    Cudd_Ref(conjunction);
    for (int i = 0; i < place_count; i++) {
        DdNode *next_value = next_place(manager, vars[i], (int)((pre_mask >> i) & 1),
                                        (int)((post_mask >> i) & 1));
        Cudd_Ref(next_value);
        /* x'_i <-> next_i */
        DdNode *xor = Cudd_bddXor(manager, vars[place_count + i], next_value);
        Cudd_Ref(xor);
        DdNode *eq = Cudd_Not(xor);
        Cudd_Ref(eq);
        DdNode *joined = Cudd_bddAnd(manager, conjunction, eq);
        Cudd_Ref(joined);
        Cudd_RecursiveDeref(manager, conjunction);
        Cudd_RecursiveDeref(manager, eq);
        Cudd_RecursiveDeref(manager, xor);
        Cudd_RecursiveDeref(manager, next_value);
        conjunction = joined;
    }
    Cudd_RecursiveDeref(manager, enabled);
    return conjunction;
}

/* Merged transition relation T(x, x') over the 2p variables. Returns a
 * referenced node. */
static DdNode *build_relation(DdManager *manager, const PnmlNet *net, DdNode **vars,
                              int place_count) {
    DdNode *one = Cudd_ReadOne(manager);
    DdNode *relation = Cudd_Not(one);
    Cudd_Ref(relation);
    for (size_t t = 0; t < net->transition_count; t++) {
        unsigned long pre_mask, post_mask;
        transition_masks(net, t, &pre_mask, &post_mask);
        DdNode *conjunction = transition_relation(manager, vars, place_count, pre_mask, post_mask);
        DdNode *joined = Cudd_bddOr(manager, relation, conjunction);
        Cudd_Ref(joined);
        Cudd_RecursiveDeref(manager, relation);
        Cudd_RecursiveDeref(manager, conjunction);
        relation = joined;
    }
    return relation;
}

/* Initial marking over the current variables. Returns a referenced node. */
static DdNode *initial_marking(DdManager *manager, const PnmlNet *net, DdNode **vars,
                               int place_count) {
    DdNode *one = Cudd_ReadOne(manager);
    DdNode *marking = one;
    Cudd_Ref(marking);
    for (int i = 0; i < place_count; i++) {
        DdNode *lit = net->places[i].initial_marking ? vars[i] : Cudd_Not(vars[i]);
        DdNode *joined = Cudd_bddAnd(manager, marking, lit);
        Cudd_Ref(joined);
        Cudd_RecursiveDeref(manager, marking);
        marking = joined;
    }
    return marking;
}

/* Cube of the current-marking variables, for the existential
 * abstraction of the image. Returns a referenced node. */
static DdNode *current_cube(DdManager *manager, DdNode **vars, int place_count) {
    DdNode *one = Cudd_ReadOne(manager);
    DdNode *cube = one;
    Cudd_Ref(cube);
    for (int i = 0; i < place_count; i++) {
        DdNode *joined = Cudd_bddAnd(manager, cube, vars[i]);
        Cudd_Ref(joined);
        Cudd_RecursiveDeref(manager, cube);
        cube = joined;
    }
    return cube;
}

/* Fixpoint: R <- R OR exists x. (T AND R); swaps the next-marking
 * variables of the image back onto the current ones. Returns the final
 * referenced reachable set. */
static DdNode *reach_fixpoint(DdManager *manager, DdNode *relation, DdNode *reachable,
                              DdNode *cube, DdNode **x_vars, DdNode **xp_vars,
                              int place_count) {
    for (;;) {
        DdNode *image = Cudd_bddAndAbstract(manager, relation, reachable, cube);
        Cudd_Ref(image);
        DdNode *renamed = Cudd_bddSwapVariables(manager, image, x_vars, xp_vars, place_count);
        Cudd_Ref(renamed);
        Cudd_RecursiveDeref(manager, image);
        DdNode *next_set = Cudd_bddOr(manager, reachable, renamed);
        Cudd_Ref(next_set);
        Cudd_RecursiveDeref(manager, renamed);
        int same = (next_set == reachable);
        if (!same) {
            Cudd_RecursiveDeref(manager, reachable);
            reachable = next_set;
        } else {
            Cudd_RecursiveDeref(manager, next_set);
            break;
        }
    }
    return reachable;
}

int main(int argc, char **argv) {
    const char *charge = argc > 1 ? argv[1] : "stdin";
    /* Library initialization, outside the measured block. */
    PnmlNet net;
    if (pnml_mini_parse(&net) != 0) return 1;
    int p = (int)net.place_count;
    int n = 2 * p;
    DdManager *manager = Cudd_Init(
        n, 0,
        environment_slots("CUDD_UNIQUE_SLOTS", CUDD_UNIQUE_SLOTS),
        environment_slots("CUDD_CACHE_SLOTS", CUDD_CACHE_SLOTS),
        0
    );
    /* All intermediate diagrams are referenced explicitly; disable the
     * garbage collector so a rehash can never collect them. */
    Cudd_DisableGarbageCollection(manager);
    DdNode **vars = (DdNode **)malloc(n * sizeof(DdNode *));
    /* Interleaved order x0, x0', x1, x1', ...: the transition relation
     * stays small (the MCC-recommended order for relational products);
     * the block order x* then x'* makes the relation explode. */
    for (int i = 0; i < p; i++) {
        vars[i] = Cudd_bddNewVar(manager);
        vars[p + i] = Cudd_bddNewVar(manager);
    }

    /* Measured block: relation construction + reachability fixpoint + counting. */
    double start = now_ms();

    DdNode *relation = build_relation(manager, &net, vars, p);
    DdNode *reachable = initial_marking(manager, &net, vars, p);
    DdNode *cube = current_cube(manager, vars, p);
    /* The image is a function of the next-marking variables x'_i;
     * swap them with the current-marking variables x_i to accumulate. */
    DdNode **x_vars = (DdNode **)malloc(p * sizeof(DdNode *));
    DdNode **xp_vars = (DdNode **)malloc(p * sizeof(DdNode *));
    for (int i = 0; i < p; i++) {
        x_vars[i] = vars[i];
        xp_vars[i] = vars[p + i];
    }
    reachable = reach_fixpoint(manager, relation, reachable, cube, x_vars, xp_vars, p);
    Cudd_RecursiveDeref(manager, cube);
    Cudd_RecursiveDeref(manager, relation);
    free(x_vars);
    free(xp_vars);

    /* Cross-check constant: reachable markings = minterms of R over x. */
    /* R depends only on the p current-marking variables: the minterm
     * count over all 2p variables is the reachable count times 2^p. */
    long double minterms = Cudd_LdblCountMinterm(manager, reachable, n);
    long satisfactions = (long)(minterms / (long double)(1UL << p));
    seen_init(SEEN_MINIMUM_ENTRIES);
    count_pairs(reachable);
    double time_ms = now_ms() - start;
    long rss = rss_max_kib();

    printf("{\"tool\":\"cudd\",\"variant\":\"reach\",\"charge\":\"%s\",\"parameters\":{\"p\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%lu,\"satisfactions\":%ld}\n",
           charge, p, time_ms, rss, seen_count, satisfactions);
    fflush(stdout);
    Cudd_RecursiveDeref(manager, reachable);
    pnml_mini_free(&net);
    return 0;
}
