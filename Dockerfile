# Stage 1: Build & Cargo Tester (runs cargo check + full test suite)
FROM rust:slim-bookworm AS tester

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src ./src
COPY tests ./tests
COPY data ./data

RUN cargo check --workspace --all-targets --locked
RUN cargo test --workspace --release --locked

# Stage 2: Release Binary Builder
FROM tester AS builder
RUN cargo build --release --locked

# Stage 3: Minimal Production Runtime
FROM debian:bookworm-slim AS runtime

WORKDIR /app
COPY --from=builder /app/target/release/yubi-bond-pricer /usr/local/bin/yubi-bond-pricer
COPY --from=builder /app/data ./data

ENTRYPOINT ["yubi-bond-pricer"]
CMD ["run", "--market", "data/sample_market.json", "--bonds", "data/sample_bonds.json", "--bench-count", "10000"]
