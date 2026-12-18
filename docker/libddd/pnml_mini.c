#include "pnml_mini.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static char *read_all_stdin(void) {
    size_t capacity = 1 << 16;
    size_t length = 0;
    char *buffer = (char *)malloc(capacity);
    if (!buffer) return NULL;
    size_t got;
    while ((got = fread(buffer + length, 1, capacity - length - 1, stdin)) > 0) {
        length += got;
        if (capacity - length - 1 == 0) {
            capacity *= 2;
            char *grown = (char *)realloc(buffer, capacity);
            if (!grown) { free(buffer); return NULL; }
            buffer = grown;
        }
    }
    buffer[length] = '\0';
    return buffer;
}

/* Finds attribute name="value" inside the tag starting at `tag`. */
static int tag_attribute(const char *tag, const char *name, char *out, size_t out_size) {
    char pattern[160];
    snprintf(pattern, sizeof pattern, "%s=\"", name);
    const char *hit = strstr(tag, pattern);
    if (!hit) return 0;
    hit += strlen(pattern);
    const char *end = strchr(hit, '"');
    if (!end || (size_t)(end - hit) >= out_size) return 0;
    memcpy(out, hit, (size_t)(end - hit));
    out[end - hit] = '\0';
    return 1;
}

/* Finds the inner text of <initialMarking>...<text>N</text>...</initialMarking>
 * within the place element body [body, body_end). */
static unsigned long place_initial_marking(const char *body, const char *body_end) {
    const char *tag = strstr(body, "<initialMarking>");
    if (!tag || tag >= body_end) return 0;
    const char *text = strstr(tag, "<text>");
    if (!text || text >= body_end) return 0;
    text += strlen("<text>");
    return strtoul(text, NULL, 10);
}

/* Arc weight of one arc element: the weight="W" attribute of the tag,
 * else the <inscription>...<text>W</text> child, else 1. `tag_end`
 * points at the '>' closing the arc tag; a self-closing tag ("/>") has
 * no inscription child. */
static unsigned long arc_weight(const char *tag, const char *tag_end) {
    char raw[32];
    if (tag_attribute(tag, "weight", raw, sizeof raw)) return strtoul(raw, NULL, 10);
    if (tag_end >= tag && tag_end[-1] == '/') return 1; /* self-closing */
    const char *close = strstr(tag_end, "</arc>");
    if (!close) return 1;
    const char *tag_open = strstr(tag_end, "<inscription>");
    if (!tag_open || tag_open >= close) return 1;
    const char *text = strstr(tag_open, "<text>");
    if (!text || text >= close) return 1;
    return strtoul(text + strlen("<text>"), NULL, 10);
}

static int pnml_mini_parse_impl(PnmlNet *net, int allow_unsafe) {
    char *doc = read_all_stdin();
    if (!doc) return 2;
    memset(net, 0, sizeof *net);
    size_t place_cap = 16, transition_cap = 16, arc_cap = 32;
    net->places = (PnmlPlace *)malloc(place_cap * sizeof(PnmlPlace));
    net->transitions = (PnmlTransition *)malloc(transition_cap * sizeof(PnmlTransition));
    net->arcs = (PnmlArc *)malloc(arc_cap * sizeof(PnmlArc));
    if (!net->places || !net->transitions || !net->arcs) return 2;

    const char *cursor = doc;
    while ((cursor = strstr(cursor, "<place ")) != NULL) {
        const char *tag_end = strchr(cursor, '>');
        if (!tag_end) return 2;
        if (net->place_count == place_cap) {
            place_cap *= 2;
            net->places = (PnmlPlace *)realloc(net->places, place_cap * sizeof(PnmlPlace));
        }
        PnmlPlace *place = &net->places[net->place_count];
        if (!tag_attribute(cursor, "id", place->id, sizeof place->id)) return 2;
        const char *body = tag_end + 1;
        const char *close = strstr(body, "</place>");
        if (!close) return 2;
        place->initial_marking = place_initial_marking(body, close);
        if (!allow_unsafe && place->initial_marking > 1) {
            fprintf(stderr, "pnml_mini: model is not 1-safe (place %s has %lu tokens)\n",
                    place->id, place->initial_marking);
            return 2;
        }
        net->place_count++;
        cursor = close + 1;
    }
    cursor = doc;
    while ((cursor = strstr(cursor, "<transition ")) != NULL) {
        if (net->transition_count == transition_cap) {
            transition_cap *= 2;
            net->transitions =
                (PnmlTransition *)realloc(net->transitions, transition_cap * sizeof(PnmlTransition));
        }
        PnmlTransition *transition = &net->transitions[net->transition_count];
        if (!tag_attribute(cursor, "id", transition->id, sizeof transition->id)) return 2;
        net->transition_count++;
        cursor = strchr(cursor, '>');
        if (!cursor) return 2;
        cursor++;
    }
    cursor = doc;
    while ((cursor = strstr(cursor, "<arc ")) != NULL) {
        if (net->arc_count == arc_cap) {
            arc_cap *= 2;
            net->arcs = (PnmlArc *)realloc(net->arcs, arc_cap * sizeof(PnmlArc));
        }
        PnmlArc *arc = &net->arcs[net->arc_count];
        if (!tag_attribute(cursor, "source", arc->source, sizeof arc->source)) return 2;
        if (!tag_attribute(cursor, "target", arc->target, sizeof arc->target)) return 2;
        const char *tag_end = strchr(cursor, '>');
        if (!tag_end) return 2;
        arc->weight = arc_weight(cursor, tag_end);
        net->arc_count++;
        cursor = tag_end + 1;
    }
    free(doc);
    /* Parser bound only. The lanes that keep places in u64 bitmasks
     * (cudd, sylvan) enforce their own structural limit of 64 places;
     * the index-based lanes (libsdd, libddd, oxidd) go as high as the
     * parser allows. */
    if (net->place_count == 0 || net->place_count > 4096) {
        fprintf(stderr, "pnml_mini: unsupported place count %zu\n", net->place_count);
        return 2;
    }
    return 0;
}

int pnml_mini_parse(PnmlNet *net) {
    return pnml_mini_parse_impl(net, 0);
}

int pnml_mini_parse_multi(PnmlNet *net) {
    return pnml_mini_parse_impl(net, 1);
}

long pnml_mini_place_index(const PnmlNet *net, const char *id) {
    for (size_t i = 0; i < net->place_count; i++) {
        if (strcmp(net->places[i].id, id) == 0) return (long)i;
    }
    return -1;
}

void pnml_mini_free(PnmlNet *net) {
    free(net->places);
    free(net->transitions);
    free(net->arcs);
    memset(net, 0, sizeof *net);
}
