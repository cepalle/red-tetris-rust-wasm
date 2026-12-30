# Red Tetris V4 — Pure Rust & WASM Edition

[`cepalle/red-tetris-elm-haskell`](https://github.com/cepalle/red-tetris-elm-haskell) rewritten end-to-end in **Rust** and **WebAssembly** — zero Node.js, zero npm, and zero custom JavaScript. Even `runtime.js` is replaced by direct `web-sys` bindings in Rust.

## What's New in V4

- **Single Cargo workspace**: shared wire protocol (`crates/protocol`), authoritative Axum/Tokio/WebSocket server (`crates/server`), pure Rust/WASM client (`crates/client`), and build helper (`crates/xtask`).
- **Zero custom JS**: virtual DOM reconciler (keyed lists, memoized board rows, static starfield, SVG particles), Web Audio API synthesizer with lookahead Korobeiniki scheduler, WebSocket client with exponential backoff, keyboard capture (DAS/ARR/SDF), `localStorage`, clipboard, and invitation hashes are all written in Rust via `web-sys`.
- **100% V2/V3 parity**: replays the recorded V2 fixtures (`basics.json`, `games.json`, `situations.json`, `bots.json`) — same Mulberry32 RNG, 7-bag sequence, SRS + 180° wall kicks, T-spins, scoring, garbage rules, and bot decisions.
- **Wire compatible**: preserves the exact JSON WebSocket protocol from V3.

## Requirements

- Rust toolchain with `wasm32-unknown-unknown` target
- `wasm-bindgen-cli` `0.2.131` (matching `Cargo.toml`)

## Build & Run

```bash
# Bundle the WASM client into client/dist/
cargo run -p xtask -- build-client --release

# Run the server (serves client/dist and /ws on http://localhost:4433)
cargo run --release -p red-tetris-server
```

| Variable | Default | Description |
| --- | --- | --- |
| `PORT` | `4433` | Port to listen on |
| `CLIENT_DIR` | `client/dist` | Directory containing the built WASM client |

## Docker

```bash
docker build -t red-tetris-rust-wasm .
docker run --rm -p 4433:4433 red-tetris-rust-wasm   # http://localhost:4433
```

## Tests & Checks

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p red-tetris-client --target wasm32-unknown-unknown -- -D warnings
```

## Default Controls

| Key | Action |
| --- | --- |
| `ArrowLeft` / `ArrowRight` | Move left / right |
| `ArrowDown` | Soft drop |
| `Space` | Hard drop |
| `ArrowUp` / `X` | Rotate clockwise |
| `Z` | Rotate counterclockwise |
| `A` | Rotate 180° |
| `C` / `S` / `Shift` | Hold |

## Architecture

```
crates/
  protocol/   Shared JSON wire protocol (Server + WASM Client)
  server/     rules, piece, rng, board, scoring, engine, bot, room, outbox, hub, server
  client/     settings, input, sound, effects, board, model, vdom, view/*
              wasm32-only: dom, audio, ws, runtime
  xtask/      Pure-Rust WASM bundler (`build-client [--release]`)
client/static/
  index.html  Loads ./red_tetris_client.js (wasm-bindgen ES module) + ./style.css
  style.css   Retro space-arcade stylesheet
```
