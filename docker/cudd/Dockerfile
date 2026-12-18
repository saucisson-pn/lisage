FROM ubuntu:24.04

RUN apt-get update -qq && apt-get install -y -qq \
    build-essential \
    git \
    ca-certificates \
    autoconf \
    automake \
    libtool \
    perl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/cudd

# Pin by commit SHA (tag cudd-3.0.0 = fc30c18f8db2e7d03d13241038b61eb0056a734e)
# The git checkout has no generated configure script: autoreconf first.
RUN git clone --depth 1 https://github.com/ivmai/cudd.git . \
    && git fetch --depth 1 origin fc30c18f8db2e7d03d13241038b61eb0056a734e \
    && git checkout fc30c18f8db2e7d03d13241038b61eb0056a734e \
    && autoreconf -fi

RUN ./configure --enable-shared --enable-obj --disable-dependency-tracking \
    && make -j"$(nproc)" \
    && make install \
    && ldconfig

# CUDD counting binary for the local differential (outside CI, ADR-0107).
# Reads from stdin: n (number of variables) then 2^n 0/1 values (truth table).
# Writes to stdout: the number of nodes of the CUDD BDD (an integer followed by a newline).
COPY cudd_count.c /opt/cudd_count.c
COPY cudd_measure.c /opt/cudd_measure.c
COPY cudd_reach.c /opt/cudd_reach.c
COPY pnml_mini.c /opt/pnml_mini.c
COPY pnml_mini.h /opt/pnml_mini.h
# Build-time smoke on the n=2 XOR truth table: 5 nodes in the cross-check
# convention (the same value the C6 constants pin in CI). The JSON pin is
# exact: satisfactions follows nodes in the pinned key order, so the
# trailing comma rejects any 5-prefixed count (50, 57, ...).
RUN gcc -O2 /opt/cudd_count.c -o /usr/local/bin/cudd_count \
        -I/usr/local/include -L/usr/local/lib -lcudd \
    && gcc -O2 /opt/cudd_measure.c -o /usr/local/bin/cudd_measure \
        -I/usr/local/include -L/usr/local/lib -lcudd \
    && [ "$(printf '2\n0 1 1 0\n' | cudd_count)" = "5" ] \
    && printf '2\n0 1 1 0\n' | cudd_measure | grep -q '"nodes":5,'

# Problem-level witness (M11-8, issue #167): PNML model on stdin,
# reachable-state space by symbolic fixpoint, variant "reach".
# Build-time smoke on a two-place one-token net (p0 -> p1): two
# reachable markings.
RUN gcc -O2 /opt/cudd_reach.c /opt/pnml_mini.c -o /usr/local/bin/cudd_reach \
        -I/opt -I/usr/local/include -L/usr/local/lib -lcudd \
    && printf '<?xml version="1.0"?><pnml><net id="t"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' \
        | cudd_reach smoke | grep -q '"variant":"reach"' \
    && printf '<?xml version="1.0"?><pnml><net id="t"><page id="pg"><place id="p0"><initialMarking><text>1</text></initialMarking></place><place id="p1"><initialMarking><text>0</text></initialMarking></place><transition id="t0"></transition><arc id="a0" source="p0" target="t0"></arc><arc id="a1" source="t0" target="p1"></arc></page></net></pnml>' \
        | cudd_reach smoke | grep -q '"satisfactions":2'

CMD ["/bin/bash"]
