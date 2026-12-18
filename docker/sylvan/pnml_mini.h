/* Minimal PNML reader for the problem-level witnesses (M11-8, issue
 * #167): reads the whole stdin, extracts places (id, initial marking),
 * transitions (id) and arcs (source, target) of a flat <net> with one
 * <page>. Unit arc weights, 1-safe models only - the reach witnesses
 * reject a place with more than one initial token.
 *
 * Shared by the cudd / sylvan / oxidd / libddd reach witnesses; each
 * docker context copies this pair next to its Dockerfile. */
#ifndef PNML_MINI_H
#define PNML_MINI_H

#include <stddef.h>

typedef struct {
    char id[128];
    unsigned long initial_marking;
} PnmlPlace;

typedef struct {
    char id[128];
} PnmlTransition;

typedef struct {
    char source[128];
    char target[128];
} PnmlArc;

typedef struct {
    PnmlPlace *places;
    size_t place_count;
    PnmlTransition *transitions;
    size_t transition_count;
    PnmlArc *arcs;
    size_t arc_count;
} PnmlNet;

/* Parses the whole of stdin. Returns 0 on success, 2 on malformed input
 * or a non-1-safe model (initial marking > 1). */
int pnml_mini_parse(PnmlNet *net);

/* Place index by identifier, -1 when absent. */
long pnml_mini_place_index(const PnmlNet *net, const char *id);

void pnml_mini_free(PnmlNet *net);

#endif
