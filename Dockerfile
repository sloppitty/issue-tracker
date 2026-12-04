# syntax=docker/dockerfile:1

# ---- web: Vue dashboard -> /src/web/dist ----
FROM node:24-slim AS web-builder
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0
RUN corepack enable && corepack prepare pnpm@10 --activate
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# ---- rust: server binary -> /src/target/release/server ----
FROM rust:1-bookworm AS rust-builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY migrations/ ./migrations/
COPY crates/ ./crates/
RUN cargo build --release --bin server

# ---- runtime ----
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home --shell /usr/sbin/nologin app
COPY --from=rust-builder /src/target/release/server /usr/local/bin/server
COPY --from=web-builder /src/web/dist /app/static
ENV BIND_ADDR=0.0.0.0:8080 \
    STATIC_DIR=/app/static
EXPOSE 8080
USER app
ENTRYPOINT ["/usr/local/bin/server"]
