# ---- Build stage ----
FROM rust:1-slim-bookworm AS builder

WORKDIR /build

# Cache dependency compilation separately from source.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src api local \
    && printf 'fn main() {}\n' > local/main.rs \
    && printf '' > src/lib.rs \
    && printf 'fn main() {}\n' > api/kaze.rs \
    && cargo build --release --locked --bin kaze-anime-api \
    && rm -rf src api local

COPY src ./src
COPY api ./api
COPY local ./local
COPY tests ./tests

# Rebuild dengan sumber asli. Hanya binary server lokal yang diikutkan;
# handler Vercel tidak perlu masuk image.
RUN touch local/main.rs src/lib.rs \
    && cargo build --release --locked --bin kaze-anime-api \
    && strip target/release/kaze-anime-api

# ---- Runtime stage ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 kaze

COPY --from=builder /build/target/release/kaze-anime-api /usr/local/bin/kaze-anime-api

USER kaze
WORKDIR /home/kaze

ENV KAZE_HOST=0.0.0.0 \
    KAZE_PORT=3000 \
    RUST_LOG=kaze_anime_api=info,tower_http=info

EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["curl", "--fail", "--silent", "--max-time", "4", "http://127.0.0.1:3000/health"]

ENTRYPOINT ["/usr/local/bin/kaze-anime-api"]
