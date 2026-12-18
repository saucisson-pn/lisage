FROM ubuntu:24.04

RUN apt-get update -qq && apt-get install -y -qq \
    build-essential \
    git \
    ca-certificates \
    libboost-dev \
    libboost-context-dev \
    libboost-coroutine-dev \
    libboost-system-dev \
    libboost-thread-dev \
    && rm -rf /var/lib/apt/lists/*

# Header-only library: vendored at the pinned commit SHA
# (ahamez/libsdd main @ 5c3deb43523d062929f169c3d7a301240f0fb811) with a
# small instrumentation patch (sdd/sdd_stats.hh + counters at the sum /
# apply / fixpoint / rewrite / intern choke points, enabled by
# LIBSDD_STATS=1 for the operation trace export, M11-8 issue #167).
COPY libsdd-src /opt/libsdd

# Problem-level reach witnesses (M11-8, issue #167): raw PNML on stdin, one
# JSON line of the confrontation protocol on stdout. Two binaries from one
# source: libsdd_ddd_reach (flat DDD, sdd::conf1) and libsdd_sdd_reach
# (hierarchical SDD, sdd::conf2), both with saturation.
COPY libsdd_reach.cpp /opt/libsdd_reach.cpp
COPY libsdd_ctl.cpp /opt/libsdd_ctl.cpp
COPY pnml_mini.c /opt/pnml_mini.c
COPY pnml_mini.h /opt/pnml_mini.h

# Build-time smoke on a 2-place/1-transition model: 2 reachable states,
# EF(p1) covers both. Each check echoes its verdict so a failure names
# the broken binary.
RUN g++ -O2 -std=c++14 -DLIBSDD_FLAT /opt/libsdd_reach.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_ddd_reach \
        -I/opt -I/opt/libsdd \
    && g++ -O2 -std=c++14 /opt/libsdd_reach.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_sdd_reach \
        -I/opt -I/opt/libsdd \
    && g++ -O2 -std=c++14 -DLIBSDD_HIERARCHICAL /opt/libsdd_reach.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_hsdd_reach \
        -I/opt -I/opt/libsdd \
    && g++ -O2 -std=c++14 -DLIBSDD_HIERARCHICAL /opt/libsdd_ctl.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_hsdd_ctl \
        -I/opt -I/opt/libsdd \
    && g++ -O2 -std=c++14 -DLIBSDD_FLAT /opt/libsdd_ctl.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_ddd_ctl \
        -I/opt -I/opt/libsdd \
    && g++ -O2 -std=c++14 /opt/libsdd_ctl.cpp /opt/pnml_mini.c -o /usr/local/bin/libsdd_sdd_ctl \
        -I/opt -I/opt/libsdd
RUN printf '<?xml version="1.0"?><pnml><net id="smoke"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' > /tmp/smoke.pnml \
    && libsdd_ddd_reach smoke < /tmp/smoke.pnml | grep -q '"satisfactions":2}' && echo "smoke ddd ok" \
    && libsdd_sdd_reach smoke < /tmp/smoke.pnml | grep -q '"satisfactions":2}' && echo "smoke sdd ok" \
    && libsdd_hsdd_reach smoke < /tmp/smoke.pnml | grep -q '"satisfactions":2}' && echo "smoke hsdd ok" \
    && libsdd_hsdd_ctl smoke p1 p0 < /tmp/smoke.pnml | grep -q '"satisfactions_EF_A_in_R":2,' && echo "smoke ctl ok" \
    && libsdd_ddd_ctl smoke p1 p0 < /tmp/smoke.pnml | grep -q '"satisfactions_EF_A_in_R":2,' && echo "smoke ddd-ctl ok" \
    && libsdd_sdd_ctl smoke p1 p0 < /tmp/smoke.pnml | grep -q '"satisfactions_EF_A_in_R":2,' && echo "smoke sdd-ctl ok"

CMD ["/bin/bash"]
