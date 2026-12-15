FROM ubuntu:24.04

RUN apt-get update -qq && apt-get install -y -qq \
    build-essential \
    git \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Rust toolchain (local witness image only, never built or run in CI, ADR-0107).
# Download and install are separate steps: a `curl | sh` pipe would mask a
# failed download (sh exits 0 on empty stdin, dash has no pipefail).
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup-init.sh
RUN sh /tmp/rustup-init.sh -y --profile minimal --default-toolchain stable
ENV PATH="/root/.cargo/bin:${PATH}"

WORKDIR /opt/oxidd

# Pin by commit SHA (oxidd/oxidd main @ c7a458df8b747a3ee44d0e9e61059a1621865fcd).
RUN git clone --depth 1 https://github.com/oxidd/oxidd.git . \
    && git fetch --depth 1 origin c7a458df8b747a3ee44d0e9e61059a1621865fcd \
    && git checkout c7a458df8b747a3ee44d0e9e61059a1621865fcd

# Counting binary for the local differential (outside CI).
# Reads on stdin: n (number of variables) then 2^n values 0/1 (truth table).
# Writes on stdout one JSON line of the confrontation protocol (tool,
# variant, charge, parameters, time_ms, rss_max_kib, nodes, satisfactions).
COPY oxidd_count/ /opt/oxidd_count/
WORKDIR /opt/oxidd_count
# Build-time smoke on the n=2 XOR truth table: 5 nodes in the cross-check
# convention. The pin is exact: satisfactions follows nodes in the pinned
# key order, so the trailing comma rejects any 5-prefixed count (50, 57, ...).
RUN cargo build --release \
    && cp target/release/oxidd_count /usr/local/bin/oxidd_count \
    && printf '2\n0 1 1 0\n' | oxidd_count | grep -q '"nodes":5,'

CMD ["/bin/bash"]
