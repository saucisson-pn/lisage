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

static PnmlNet g_net;
static int g_p;
static double g_time_ms = 0.0;
static size_t g_nodes = 0;
static uint64_t g_satisfactions = 0;

static unsigned int environment_workers(void) {
    const char *raw = getenv("SYLVAN_WORKERS");
    if (raw == NULL) return 2; /* autodetect (16) is the slow case here */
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

VOID_TASK_0(reach_task)
{
    int p = g_p;
    double start = now_ms();
    BDD *cur = (BDD *)malloc(p * sizeof(BDD));
    BDD *nxt = (BDD *)malloc(p * sizeof(BDD));
    BDDSET all_vars = sylvan_set_empty();
    for (int i = 0; i < p; i++) {
        cur[i] = sylvan_ithvar(2 * i);
        nxt[i] = sylvan_ithvar(2 * i + 1);
        all_vars = sylvan_set_add(all_vars, 2 * i);
        all_vars = sylvan_set_add(all_vars, 2 * i + 1);
    }
    BDDSET cur_vars = sylvan_set_empty();
    for (int i = 0; i < p; i++) cur_vars = sylvan_set_add(cur_vars, 2 * i);

    /* Merged transition relation over the interleaved variables. */
    BDD relation = sylvan_false;
    sylvan_protect(&relation);
    for (size_t t = 0; t < g_net.transition_count; t++) {
        unsigned long pre_mask = 0, post_mask = 0;
        for (size_t a = 0; a < g_net.arc_count; a++) {
            if (strcmp(g_net.arcs[a].target, g_net.transitions[t].id) != 0) continue;
            long index = pnml_mini_place_index(&g_net, g_net.arcs[a].source);
            if (index >= 0) pre_mask |= 1UL << index;
        }
        for (size_t a = 0; a < g_net.arc_count; a++) {
            if (strcmp(g_net.arcs[a].source, g_net.transitions[t].id) != 0) continue;
            long index = pnml_mini_place_index(&g_net, g_net.arcs[a].target);
            if (index >= 0) post_mask |= 1UL << index;
        }
        BDD conj = sylvan_true;
        sylvan_protect(&conj);
        for (int i = 0; i < p; i++) {
            if ((pre_mask >> i) & 1) conj = sylvan_and(conj, cur[i]);
        }
        for (int i = 0; i < p; i++) {
            BDD nv = next_place(cur[i], (int)((pre_mask >> i) & 1), (int)((post_mask >> i) & 1));
            BDD eq = sylvan_not(sylvan_xor(nxt[i], nv)); /* x'_i <-> next_i */
            conj = sylvan_and(conj, eq);
        }
        relation = sylvan_or(relation, conj);
        sylvan_unprotect(&conj);
    }

    /* Initial marking over the current variables. */
    BDD visited = sylvan_true;
    sylvan_protect(&visited);
    for (int i = 0; i < p; i++) {
        BDD lit = g_net.places[i].initial_marking ? cur[i] : sylvan_not(cur[i]);
        visited = sylvan_and(visited, lit);
    }

    /* Fixpoint with the relation product. */
    for (;;) {
        BDD image = sylvan_relnext(visited, relation, all_vars);
        BDD next = sylvan_or(visited, image);
        if (next == visited) break;
        visited = next;
    }
    sylvan_unprotect(&relation);

    g_satisfactions = (uint64_t)sylvan_satcount(visited, cur_vars);
    g_nodes = sylvan_nodecount(visited);
    sylvan_unprotect(&visited);
    g_time_ms = now_ms() - start;
}

int main(int argc, char **argv) {
    const char *charge = argc > 1 ? argv[1] : "stdin";
    if (pnml_mini_parse(&g_net) != 0) return 1;
    /* Structural limit of this lane: pre/post masks are u64, one bit per place. */
    if (g_net.place_count > 64) {
        fprintf(stderr, "sylvan_reach: u64 place masks support at most 64 places (got %zu)\n", g_net.place_count);
        return 1;
    }
    g_p = (int)g_net.place_count;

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
    printf("{\"tool\":\"sylvan\",\"variant\":\"reach\",\"representation\":\"flat\",\"charge\":\"%s\",\"parameters\":{\"p\":\"%d\"},\"time_ms\":%.3f,\"rss_max_kib\":%ld,\"nodes\":%zu,\"satisfactions\":%llu}\n",
           charge, g_p, g_time_ms, rss, g_nodes, (unsigned long long)g_satisfactions);
    fflush(stdout);
    pnml_mini_free(&g_net);
    sylvan_quit();
    lace_stop();
    return 0;
}
