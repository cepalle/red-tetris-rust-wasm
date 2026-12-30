FROM rust:1.95-slim AS builder
RUN rustup target add wasm32-unknown-unknown \
 && cargo install --locked wasm-bindgen-cli --version 0.2.131
WORKDIR /app
COPY Cargo.toml ./
COPY crates/ ./crates/
COPY client/static/ ./client/static/
RUN cargo run --release -p xtask -- build-client --release \
 && cargo build --release -p red-tetris-server

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/red-tetris-server /usr/local/bin/
COPY --from=builder /app/client/dist /srv/client
ENV PORT=4433 CLIENT_DIR=/srv/client
USER nobody
EXPOSE 4433
CMD ["red-tetris-server"]
