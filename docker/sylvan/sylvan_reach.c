#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include <sylvan.h>
#include <sylvan_bdd.h>
#include <lace.h>

#include "pnml_mini.h"

/*
 * Problem-level witness for Sylvan (M11-8, issue #167): reads a 1-safe
 * PNML model on stdin, computes the reachable-state space by symbolic
 * fixpoint with sylvan_relnext (the relation-product + rename operation
 * used by Sylvan's model-checking example), variant "reach". The
 * cross-check constant is satisfactions = the number of reachable
 * markings; nodes is the node count of the reachable-set BDD.
 *
 * Variable layout (the model-checking convention, as in Sylvan's bddmc
 * example): variable 2i = current marking of place i, 2i+1 = next.
 */

#define LACE_WORKER_STACK_SIZE (1LL << 20)
/* Table/cache defaults tuned on the reach charges: the models of the
 * campaign fit in a fraction of sylvan's default tables (2^22..2^26
 * nodes = 71MB RSS), and one or two lace workers beat the autodetected
 * 16 (work stealing overhead dominates on these small DDs). */
#define TABLE_SIZE_MINIMUM (1LL << 20)
#define TABLE_SIZE_MAXIMUM (1LL << 22)
#define CACHE_SIZE_MINIMUM (1LL << 18)
#define CACHE_SIZE_MAXIMUM (1LL << 20)
/* Default lace worker count: one or two beat the autodetected 16 (work
 * stealing overhead dominates on these small DDs). */
#define DEFAULT_WORKER_COUNT 2
/* Current and next variable of place i in the interleaved layout. */
#define CURRENT_VARIABLE(place) (2 * (place))
#define NEXT_VARIABLE(place) (2 * (place) + 1)

static PnmlNet g_net;
static int g_place_count;
static double g_time_ms = 0.0;
static size_t g_nodes = 0;
static uint64_t g_satisfactions = 0;

static unsigned int environment_workers(void) {
    const char *raw = getenv("SYLVAN_WORKERS");
    if (raw == NULL) return DEFAULT_WORKER_COUNT;
    int value = atoi(raw);
    return value >= 0 ? (unsigned int)value : 0;
}

static size_t environment_size(const char *name, size_t fallback) {
    const char *raw = getenv(name);
    if (raw == NULL) return fallback;
    long value = atol(raw);
    return value > 0 ? (size_t)value : fallback;
}

static long rss_max_kib(void) {
    FILE *status = fopen("/proc/self/status", "r");
    if (!status) { fprintf(stderr, "sylvan_reach: /proc/self/status unreadable\n"); exit(2); }
    char line[256];
    long rss = -1;
    while (fgets(line, sizeof line, status)) {
        if (strncmp(line, "VmHWM:", 6) == 0) {
            rss = strtol(line + 6, NULL, 10);
            break;
        }
    }
    fclose(status);
    if (rss < 0) { fprintf(stderr, "sylvan_reach: VmHWM absent\n"); exit(2); }
    return rss;
}

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000.0 + ts.tv_nsec / 1.0e6;
}

/* BDD of next_i = (x_i AND NOT pre) OR post. */
static BDD next_place(BDD x, int pre, int post) {
    BDD pre_const = pre ? sylvan_true : sylvan_false;
    BDD post_const = post ? sylvan_true : sylvan_false;
    BDD kept = sylvan_and(x, sylvan_not(pre_const));
    return sylvan_or(kept, post_const);
}

/* Pre/post masks of one transition over the place bits. */
static void transition_masks(size_t transition_index, unsigned long *pre_mask,
                             unsigned long *post_mask) {
    *pre_mask = 0;
    *post_mask = 0;
    for (size_t a = 0; a < g_net.arc_count; a++) {
        if (strcmp(g_net.arcs[a].target, g_net.transitions[transition_index].id) != 0) continue;
        long index = pnml_mini_place_index(&g_net, g_net.arcs[a].source);
        if (index >= 0) *pre_mask |= 1UL << index;
    }
    for (size_t a = 0; a < g_net.arc_count; a++) {
        if (strcmp(g_net.arcs[a].source, g_net.transitions[transition_index].id) != 0) continue;
        long index = pnml_mini_place_index(&g_net, g_net.arcs[a].target);
        if (index >= 0) *post_mask |= 1UL << index;
    }
}

/* Conjunction of one transition: pre literals on the current variables
 * and the next-state equations x'_i <-> next_i on the interleaved ones. */
static BDD transition_relation(const BDD *current_vars, const BDD *next_vars,
                               int place_count, unsigned long pre_mask,
                               unsigned long post_mask) {
    BDD conjunction = sylvan_true;
    sylvan_protect(&conjunction);
    for (int i = 0; i < place_count; i++) {
        if ((pre_mask >> i) & 1) conjunction = sylvan_and(conjunction, current_vars[i]);
    }
    for (int i = 0; i < place_count; i++) {
        BDD next_value = next_place(current_vars[i], (int)((pre_mask >> i) & 1),
                                    (int)((post_mask >> i) & 1));
        BDD equation = sylvan_not(sylvan_xor(next_vars[i], next_value));
        conjunction = sylvan_and(conjunction, equation);
    }
    return conjunction;
}

/* Merged transition relation over the interleaved variables. */
static BDD build_relation(const BDD *current_vars, const BDD *next_vars, int place_count) {
    BDD relation = sylvan_false;
    sylvan_protect(&relation);
    for (size_t t = 0; t < g_net.transition_count; t++) {
        unsigned long pre_mask, post_mask;
        transition_masks(t, &pre_mask, &post_mask);
        BDD conjunction = transition_relation(current_vars, next_vars, place_count,
                                               pre_mask, post_mask);
        relation = sylvan_or(relation, conjunction);
        sylvan_unprotect(&conjunction);
    }
    return relation;
}

/* Initial marking over the current variables. */
static BDD initial_marking(const BDD *current_vars, int place_count) {
    BDD marking = sylvan_true;
    sylvan_protect(&marking);
    for (int i = 0; i < place_count; i++) {
        BDD literal = g_net.places[i].initial_marking ? current_vars[i]
                                                      : sylvan_not(current_vars[i]);
        marking = sylvan_and(marking, literal);
    }
    return marking;
}

VOID_TASK_0(reach_task)
{
    int place_count = g_place_count;
    double start = now_ms();
    BDD *current_vars = (BDD *)malloc(place_count * sizeof(BDD));
    BDD *next_vars = (BDD *)malloc(place_count * sizeof(BDD));
    BDDSET all_vars = sylvan_set_empty();
    for (int i = 0; i < place_count; i++) {
        current_vars[i] = sylvan_ithvar(CURRENT_VARIABLE(i));
        next_vars[i] = sylvan_ithvar(NEXT_VARIABLE(i));
        all_vars = sylvan_set_add(all_vars, CURRENT_VARIABLE(i));
        all_vars = sylvan_set_add(all_vars, NEXT_VARIABLE(i));
    }
    BDDSET current_set = sylvan_set_empty();
    for (int i = 0; i < place_count; i++)
        current_set = sylvan_set_add(current_set, CURRENT_VARIABLE(i));

    BDD relation = build_relation(current_vars, next_vars, place_count);
    BDD visited = initial_marking(current_vars, place_count);
    sylvan_protect(&visited);

    /* Fixpoint with the relation product. */
    for (;;) {
        BDD image = sylvan_relnext(visited, relation, all_vars);
        BDD next_set = sylvan_or(visited, image);
        if (next_set == visited) break;
        visited = next_set;
    }
    sylvan_unprotect(&relation);

    g_satisfactions = (uint64_t)sylvan_satcount(visited, current_set);
    g_nodes = sylvan_nodecount(visited);
    sylvan_unprotect(&visited);
    g_time_ms = now_ms() - start;
}

int main(int argc, char **argv) {
    const char *charge = argc > 1 ? argv[1] : "stdin";
    if (pnml_mini_parse(&g_net) != 0) return 1;
    g_place_count = (int)g_net.place_count;

    /* Library initialization, outside the measured block. */
    lace_start(environment_workers(), LACE_WORKER_STACK_SIZE);
    sylvan_set_sizes(
        environment_size("SYLVAN_TABLE_MINIMUM", TABLE_SIZE_MINIMUM),
        environment_size("SYLVAN_TABLE_MAXIMUM", TABLE_SIZE_MAXIMUM),
        environment_size("SYLVAN_CACHE_MINIMUM", CACHE_SIZE_MINIMUM),
        environment_size("SYLVAN_CACHE_MAXIMUM", CACHE_SIZE_MAXIMUM)
    );
    sylvan_init_package();
    sylvan_init_bdd();

    RUN(reach_task);

    long rss = rss_max_kib();
    printf("{\"tool\":\"sylvan\",\"variant\":\"reach\",\"charge\":\"%s\",\"parameters\":{\"p\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%zu,\"satisfactions\":%llu}\n",
           charge, g_place_count, g_time_ms, rss, g_nodes, (unsigned long long)g_satisfactions);
    fflush(stdout);
    pnml_mini_free(&g_net);
    sylvan_quit();
    lace_stop();
    return 0;
}
