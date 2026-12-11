FROM rust:1-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY core ./core
COPY server ./server

RUN cargo build --release --locked -p read-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/read-server /usr/local/bin/read-server

ENV READ_LISTEN=0.0.0.0:8080 \
    READ_BOOKS_DIR=/books \
    READ_DATA_DIR=/data \
    RUST_LOG=info

EXPOSE 8080
VOLUME ["/books", "/data"]

ENTRYPOINT ["/usr/local/bin/read-server"]
