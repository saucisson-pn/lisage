FROM ubuntu:24.04

RUN apt-get update -qq && apt-get install -y -qq \
    build-essential \
    git \
    ca-certificates \
    autoconf \
    automake \
    libtool \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/libddd

# Pin by commit SHA (lip6/libddd main @ b775aed3e8405a8906b10f937f6dbcc4a4b8831c).
# The git checkout has no generated configure script: autoreconf first.
RUN git clone --depth 1 https://github.com/lip6/libddd.git . \
    && git fetch --depth 1 origin b775aed3e8405a8906b10f937f6dbcc4a4b8831c \
    && git checkout b775aed3e8405a8906b10f937f6dbcc4a4b8831c \
    && autoreconf -fi

RUN ./configure --disable-shared --enable-static --disable-dependency-tracking \
    && make -j"$(nproc)" \
    && make install \
    && ldconfig

# Full measurement witness for the local confrontation (outside CI,
# ADR-0107). Reads on stdin: n (number of variables) then 2^n values 0/1
# (truth table). Writes on stdout one JSON line of the confrontation
# protocol (tool, variant, charge, parameters, time_ms, rss_max_kib,
# nodes, satisfactions).
COPY libddd_measure.cpp /opt/libddd_measure.cpp
# Problem-level reach witness (M11-8, issue #167): raw PNML on stdin,
# native DDD homomorphism + fixpoint, one JSON line on stdout.
COPY libddd_reach.cpp /opt/libddd_reach.cpp
COPY pnml_mini.c /opt/pnml_mini.c
COPY pnml_mini.h /opt/pnml_mini.h
# Build-time smoke on the n=2 XOR truth table: 5 nodes in the cross-check
# convention (the same value the C6 constants pin in CI). The JSON pin is
# exact: satisfactions follows nodes in the pinned key order, so the
# trailing comma rejects any 5-prefixed count (50, 57, ...).
RUN g++ -O2 /opt/libddd_measure.cpp -o /usr/local/bin/libddd_measure \
        -I/usr/local/include -L/usr/local/lib -lDDD \
    && printf '2\n0 1 1 0\n' | libddd_measure | grep -q '"nodes":5,'

# Build-time smoke on a 2-place/1-transition model: 2 reachable markings.
RUN g++ -O2 /opt/libddd_reach.cpp /opt/pnml_mini.c -o /usr/local/bin/libddd_reach \
        -I/opt -I/usr/local/include -L/usr/local/lib -lDDD \
    && printf '<?xml version="1.0"?><pnml><net id="smoke"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' > /tmp/smoke.pnml \
    && libddd_reach smoke < /tmp/smoke.pnml | grep -q '"satisfactions":2}'

CMD ["/bin/bash"]
