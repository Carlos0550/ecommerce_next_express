FROM rust:1-slim-bookworm AS builder
WORKDIR /app

RUN apt-get update && \
    apt-get install -y --no-install-recommends build-essential pkg-config && \
    rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
RUN mkdir src && \
    echo "fn main() {}" > src/main.rs && \
    touch src/lib.rs && \
    cargo build --release && \
    rm -rf src

COPY migrations ./migrations
COPY src ./src
COPY templates ./templates
RUN touch src/main.rs src/lib.rs && cargo build --release

FROM debian:bookworm-slim AS runner
WORKDIR /app

ENV NODE_ENV=production
ENV PORT=3000

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates tini && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd --system --gid 1001 app && \
    useradd --system --uid 1001 --gid app --no-create-home app

COPY --from=builder --chown=app:app /app/target/release/cinnamon-api ./cinnamon-api
COPY --chown=app:app templates ./templates

RUN mkdir -p /app/uploads /app/uploads/storage /app/logs && \
    chown -R app:app /app

USER app

EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
  CMD ["/app/cinnamon-api", "healthcheck"]

ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["/app/cinnamon-api"]
