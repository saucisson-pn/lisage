#include "pnml_mini.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Initial capacity of the stdin buffer, doubled on growth. */
#define PNML_MINI_INITIAL_BUFFER_CAPACITY (1 << 16)
/* Capacity of the scratch buffer of an attribute pattern. */
#define PNML_MINI_ATTRIBUTE_PATTERN_CAPACITY 160
/* Initial capacities of the three element arrays, doubled on growth. */
#define PNML_MINI_INITIAL_PLACE_CAPACITY 16
#define PNML_MINI_INITIAL_TRANSITION_CAPACITY 16
#define PNML_MINI_INITIAL_ARC_CAPACITY 32
/* Maximum supported place count (the witnesses index places in a
 * fixed-width mask, one bit per place). */
#define PNML_MINI_MAXIMUM_PLACES 24
/* Error code of the parser: malformed input or a non-1-safe model. */
#define PNML_MINI_ERROR_MALFORMED 2
/* Error code of the parser: stdin read error. */
#define PNML_MINI_ERROR_READ 3
/* Error code of the parser: allocation failure. */
#define PNML_MINI_ERROR_MEMORY 4
/* Growth factor of the buffer and element-array capacities. */
#define PNML_MINI_GROWTH_FACTOR 2
/* 1-safe invariant: the maximum initial marking of a place. */
#define PNML_MINI_SAFE_MARKING_LIMIT 1

/* Reads the whole of stdin; NULL on failure with *error_code set. */
static char *read_all_stdin(int *error_code) {
    size_t capacity = PNML_MINI_INITIAL_BUFFER_CAPACITY;
    size_t length = 0;
    char *buffer = (char *)malloc(capacity);
    if (!buffer) { *error_code = PNML_MINI_ERROR_MEMORY; return NULL; }
    size_t got;
    while ((got = fread(buffer + length, 1, capacity - length - 1, stdin)) > 0) {
        length += got;
        if (capacity - length - 1 == 0) {
            capacity *= PNML_MINI_GROWTH_FACTOR;
            char *grown = (char *)realloc(buffer, capacity);
            if (!grown) { free(buffer); *error_code = PNML_MINI_ERROR_MEMORY; return NULL; }
            buffer = grown;
        }
    }
    if (ferror(stdin)) { free(buffer); *error_code = PNML_MINI_ERROR_READ; return NULL; }
    buffer[length] = '\0';
    return buffer;
}

/* Finds `needle` within [haystack, haystack_end), NULL when absent. */
static const char *find_within(const char *haystack, const char *haystack_end,
                               const char *needle) {
    size_t needle_length = strlen(needle);
    for (const char *cursor = haystack; cursor + needle_length <= haystack_end; cursor++) {
        if (memcmp(cursor, needle, needle_length) == 0) return cursor;
    }
    return NULL;
}

/* Finds attribute name="value" inside the tag [tag, tag_end). */
static int tag_attribute(const char *tag, const char *tag_end, const char *name, char *out,
                         size_t out_size) {
    char pattern[PNML_MINI_ATTRIBUTE_PATTERN_CAPACITY];
    snprintf(pattern, sizeof pattern, "%s=\"", name);
    const char *hit = find_within(tag, tag_end, pattern);
    if (!hit) return 0;
    hit += strlen(pattern);
    const char *end = strchr(hit, '"');
    if (!end || end >= tag_end || (size_t)(end - hit) >= out_size) return 0;
    memcpy(out, hit, (size_t)(end - hit));
    out[end - hit] = '\0';
    return 1;
}

/* Finds the inner text of <initialMarking><text>N</text></initialMarking>
 * within the place element body [body, body_end). */
static unsigned long place_initial_marking(const char *body, const char *body_end) {
    const char *tag = find_within(body, body_end, "<initialMarking>");
    if (!tag) return 0;
    const char *text = find_within(tag, body_end, "<text>");
    if (!text) return 0;
    text += strlen("<text>");
    return strtoul(text, NULL, 10);
}

/* Grows *array to *capacity (doubled) element slots; NULL on failure. */
static void *grow_array(void *array, size_t *capacity, size_t element_size) {
    *capacity *= PNML_MINI_GROWTH_FACTOR;
    return realloc(array, *capacity * element_size);
}

/* Parses every <place ...> element of the document. */
static int parse_places(PnmlNet *net, const char *document) {
    size_t place_capacity = PNML_MINI_INITIAL_PLACE_CAPACITY;
    net->places = (PnmlPlace *)malloc(place_capacity * sizeof(PnmlPlace));
    if (!net->places) return PNML_MINI_ERROR_MEMORY;
    const char *cursor = document;
    while ((cursor = strstr(cursor, "<place ")) != NULL) {
        const char *tag_end = strchr(cursor, '>');
        if (!tag_end) return PNML_MINI_ERROR_MALFORMED;
        if (net->place_count == place_capacity) {
            PnmlPlace *grown =
                (PnmlPlace *)grow_array(net->places, &place_capacity, sizeof(PnmlPlace));
            if (!grown) return PNML_MINI_ERROR_MEMORY;
            net->places = grown;
        }
        PnmlPlace *place = &net->places[net->place_count];
        if (!tag_attribute(cursor, tag_end, "id", place->id, sizeof place->id))
            return PNML_MINI_ERROR_MALFORMED;
        const char *body = tag_end + 1;
        const char *close = strstr(body, "</place>");
        if (!close) return PNML_MINI_ERROR_MALFORMED;
        place->initial_marking = place_initial_marking(body, close);
        if (place->initial_marking > PNML_MINI_SAFE_MARKING_LIMIT)
            return PNML_MINI_ERROR_MALFORMED;
        net->place_count++;
        cursor = close + 1;
    }
    return 0;
}

/* Parses every <transition ...> element of the document. */
static int parse_transitions(PnmlNet *net, const char *document) {
    size_t transition_capacity = PNML_MINI_INITIAL_TRANSITION_CAPACITY;
    net->transitions = (PnmlTransition *)malloc(transition_capacity * sizeof(PnmlTransition));
    if (!net->transitions) return PNML_MINI_ERROR_MEMORY;
    const char *cursor = document;
    while ((cursor = strstr(cursor, "<transition ")) != NULL) {
        const char *tag_end = strchr(cursor, '>');
        if (!tag_end) return PNML_MINI_ERROR_MALFORMED;
        if (net->transition_count == transition_capacity) {
            PnmlTransition *grown = (PnmlTransition *)grow_array(
                net->transitions, &transition_capacity, sizeof(PnmlTransition));
            if (!grown) return PNML_MINI_ERROR_MEMORY;
            net->transitions = grown;
        }
        PnmlTransition *transition = &net->transitions[net->transition_count];
        if (!tag_attribute(cursor, tag_end, "id", transition->id, sizeof transition->id))
            return PNML_MINI_ERROR_MALFORMED;
        net->transition_count++;
        cursor = tag_end + 1;
    }
    return 0;
}

/* Parses every <arc ...> element of the document. */
static int parse_arcs(PnmlNet *net, const char *document) {
    size_t arc_capacity = PNML_MINI_INITIAL_ARC_CAPACITY;
    net->arcs = (PnmlArc *)malloc(arc_capacity * sizeof(PnmlArc));
    if (!net->arcs) return PNML_MINI_ERROR_MEMORY;
    const char *cursor = document;
    while ((cursor = strstr(cursor, "<arc ")) != NULL) {
        const char *tag_end = strchr(cursor, '>');
        if (!tag_end) return PNML_MINI_ERROR_MALFORMED;
        if (net->arc_count == arc_capacity) {
            PnmlArc *grown = (PnmlArc *)grow_array(net->arcs, &arc_capacity, sizeof(PnmlArc));
            if (!grown) return PNML_MINI_ERROR_MEMORY;
            net->arcs = grown;
        }
        PnmlArc *arc = &net->arcs[net->arc_count];
        if (!tag_attribute(cursor, tag_end, "source", arc->source, sizeof arc->source))
            return PNML_MINI_ERROR_MALFORMED;
        if (!tag_attribute(cursor, tag_end, "target", arc->target, sizeof arc->target))
            return PNML_MINI_ERROR_MALFORMED;
        net->arc_count++;
        cursor = tag_end + 1;
    }
    return 0;
}

int pnml_mini_parse(PnmlNet *net) {
    int error_code = PNML_MINI_ERROR_MALFORMED;
    char *document = read_all_stdin(&error_code);
    if (!document) return error_code;
    memset(net, 0, sizeof *net);
    int status = parse_places(net, document);
    if (status == 0) status = parse_transitions(net, document);
    if (status == 0) status = parse_arcs(net, document);
    free(document);
    if (status != 0) return status;
    if (net->place_count == 0 || net->place_count > PNML_MINI_MAXIMUM_PLACES)
        return PNML_MINI_ERROR_MALFORMED;
    return 0;
}

long pnml_mini_place_index(const PnmlNet *net, const char *id) {
    for (size_t i = 0; i < net->place_count; i++) {
        if (strcmp(net->places[i].id, id) == 0) return (long)i;
    }
    return -1;
}

/* Releases the element arrays and zeroes the net. */
void pnml_mini_free(PnmlNet *net) {
    free(net->places);
    free(net->transitions);
    free(net->arcs);
    memset(net, 0, sizeof *net);
}
