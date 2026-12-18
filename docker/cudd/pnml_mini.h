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

/* Capacity of the identifier buffers of the element structs. */
#define PNML_MINI_ID_CAPACITY 128

typedef struct {
    char id[PNML_MINI_ID_CAPACITY];
    unsigned long initial_marking;
} PnmlPlace;

typedef struct {
    char id[PNML_MINI_ID_CAPACITY];
} PnmlTransition;

typedef struct {
    char source[PNML_MINI_ID_CAPACITY];
    char target[PNML_MINI_ID_CAPACITY];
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
 * or a non-1-safe model (initial marking > 1), 3 on a stdin read error,
 * 4 on an allocation failure. */
int pnml_mini_parse(PnmlNet *net);

/* Place index by identifier, -1 when absent. */
long pnml_mini_place_index(const PnmlNet *net, const char *id);

/* Releases the element arrays and zeroes the net. */
void pnml_mini_free(PnmlNet *net);

#endif
