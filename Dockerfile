FROM node:24-slim AS web
WORKDIR /src/web
RUN corepack enable && corepack prepare pnpm@12.29.0 --activate
COPY web/package.json web/pnpm-workspace.yaml web/pnpm-lock.yaml* ./
RUN pnpm install
COPY web ./
RUN pnpm build

FROM rust:1.100-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock* rust-toolchain.toml ./
COPY crates ./crates
COPY --from=web /src/web/dist ./web/dist
RUN cargo build --release -p mcps-cli

FROM debian:bookworm-slim AS slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates git \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home mcps
COPY --from=builder /src/target/release/mcps /usr/local/bin/mcps
USER mcps
EXPOSE 4242
ENV MCPS_LISTEN=0.0.0.0:4242
ENTRYPOINT ["/usr/local/bin/mcps"]
CMD ["serve"]

FROM slim AS full
USER root
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl nodejs npm python3 \
    && curl -LsSf https://astral.sh/uv/install.sh | env UV_INSTALL_DIR=/usr/local/bin sh \
    && rm -rf /var/lib/apt/lists/*
USER mcps
ENV MCPS_ALLOW_STDIO=true
