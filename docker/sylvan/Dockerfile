FROM ubuntu:24.04

RUN apt-get update -qq && apt-get install -y -qq \
    build-essential \
    git \
    ca-certificates \
    cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/sylvan

# Pin by commit SHA (tag v1.12.8 = fe8f9463a5f64ea8542534d82dd74a6766de127b).
# Sylvan fetches its Lace dependency via CMake FetchContent (pinned by Sylvan
# itself at v1.11.1), so the build needs git and network access.
RUN git clone --depth 1 https://github.com/trolando/sylvan.git . \
    && git fetch --depth 1 origin fe8f9463a5f64ea8542534d82dd74a6766de127b \
    && git checkout fe8f9463a5f64ea8542534d82dd74a6766de127b \
    && cmake -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF . \
    && cmake --build build --parallel "$(nproc)"

# Full measurement witness for the local confrontation (outside CI,
# ADR-0107). Reads on stdin: n (number of variables) then 2^n values 0/1
# (truth table). Writes on stdout one JSON line of the confrontation
# protocol (tool, variant, charge, parameters, time_ms, rss_max_kib,
# nodes, satisfactions).
# Build-time smoke on the n=2 XOR truth table: 5 nodes in the cross-check
# convention; the trailing comma makes the pin exact (satisfactions
# follows nodes in the pinned key order), rejecting any 5-prefixed count.
COPY sylvan_measure.c /opt/sylvan_measure.c
COPY sylvan_reach.c /opt/sylvan_reach.c
COPY pnml_mini.c /opt/pnml_mini.c
COPY pnml_mini.h /opt/pnml_mini.h
RUN LACE_INCLUDE="$(find build/_deps -maxdepth 3 -type d -name src -path '*lace*' | head -1)" \
    && LACE_LIB="$(find build -name 'liblace.a' | head -1)" \
    && gcc -O2 /opt/sylvan_measure.c -o /usr/local/bin/sylvan_measure \
        -I/opt/sylvan/src -I/opt/sylvan/build/src -I"$LACE_INCLUDE" -I"$(dirname "$LACE_LIB")" \
        /opt/sylvan/build/src/libsylvan.a "$LACE_LIB" \
        -lpthread -lm \
    && printf '2\n0 1 1 0\n' | sylvan_measure | grep -q '"nodes":5,'

# Problem-level witness (M11-8, issue #167): PNML on stdin, reachability
# fixpoint via sylvan_relnext. Smoke on a two-place one-token net: two
# reachable markings.
RUN gcc -O2 /opt/sylvan_reach.c /opt/pnml_mini.c -o /usr/local/bin/sylvan_reach \
        -I/opt -I/opt/sylvan/src -I/opt/sylvan/build/src \
        -I/opt/sylvan/build/_deps/lace-src/src -I/opt/sylvan/build/_deps/lace-build \
        /opt/sylvan/build/src/libsylvan.a /opt/sylvan/build/_deps/lace-build/liblace.a \
        -lpthread -lm \
    && printf '<?xml version="1.0"?><pnml><net id="t"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' \
        | sylvan_reach smoke | grep -q '"variant":"reach"' \
    && printf '<?xml version="1.0"?><pnml><net id="t"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' \
        | sylvan_reach smoke | grep -q '"satisfactions":2'

CMD ["/bin/bash"]
