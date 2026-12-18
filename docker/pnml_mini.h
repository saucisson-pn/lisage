/* Minimal PNML reader for the problem-level witnesses (M11-8, issue
 * #167): reads the whole stdin, extracts places (id, initial marking),
 * transitions (id) and arcs (source, target, weight) of a flat <net> with
 * one <page>. Arc weight: the weight="W" attribute of the arc tag, or
 * the <inscription><text>W</text></inscription> child, default 1.
 *
 * pnml_mini_parse is the strict boolean lane: 1-safe models only, a
 * place with more than one initial token is rejected. The multi-valued
 * lanes (libsdd, values are token counts) use pnml_mini_parse_multi,
 * which accepts any initial marking and carries arc weights.
 *
 * Shared by the cudd / sylvan / oxidd / libddd / libsdd reach witnesses;
 * each docker context copies this pair next to its Dockerfile. */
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
    unsigned long weight;
} PnmlArc;

typedef struct {
    PnmlPlace *places;
    size_t place_count;
    PnmlTransition *transitions;
    size_t transition_count;
    PnmlArc *arcs;
    size_t arc_count;
} PnmlNet;

/* Parses the whole of stdin, strict 1-safe lane. Returns 0 on success,
 * 2 on malformed input or a non-1-safe model (initial marking > 1). */
int pnml_mini_parse(PnmlNet *net);

/* Multi-valued lane: same parse, but any initial marking is accepted
 * and arc weights are carried (they are parsed by both variants). */
int pnml_mini_parse_multi(PnmlNet *net);

/* Place index by identifier, -1 when absent. */
long pnml_mini_place_index(const PnmlNet *net, const char *id);

void pnml_mini_free(PnmlNet *net);

#endif
