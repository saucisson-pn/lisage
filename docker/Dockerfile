# syntax=docker/dockerfile:1
# lisage image (M1-8): front build, then the Rust binary with the front
# embedded (crates/web/build.rs embeds web/dist). Published as
# ghcr.io/saucisson-pn/lisage (M1-10 deploys the daily builds from there).

FROM node:24-alpine AS front
WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock deny.toml ./
COPY crates/ ./crates/
# The real front build lands before the cargo stage so build.rs embeds it.
COPY --from=front /app/web/dist ./web/dist
RUN cargo build --release -p lisage-web

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/lisage-web /usr/local/bin/lisage-web
# Loopback-only by contract: the compose file maps 127.0.0.1:8095 -> 8080.
EXPOSE 8080
CMD ["lisage-web"]
