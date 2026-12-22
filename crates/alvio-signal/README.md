# alvio-signal

> **Axum 0.8 WebSocket signaling server, auth verifier, and lock-free room registry for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-signal.svg)](https://crates.io/crates/alvio-signal)
[![docs.rs](https://docs.rs/alvio-signal/badge.svg)](https://docs.rs/alvio-signal)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Signaling gateway & in-memory room state (`DashMap`) used by `alvio-relay` and `alvio-ingress`. For the full server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** and **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Features

- Bounded per-peer channels (`PEER_CHANNEL_CAPACITY = 256`) and atomic room join/cleanup.
- Constant-time API key & HS256 JWT verification (`AuthVerifier`, `AlvioJwtClaims`).
- Built-in moderation, waiting lobby, lobby chat, breakout rooms, live polls, spotlight, pinned announcements, collaborative whiteboard sync, and E2EE relay.
- Composable routers: `create_signaling_router`, `create_signaling_router_with_bridge`, `create_signaling_router_with_config`, and `create_signaling_routes_without_health`.

## Installation

```toml
[dependencies]
alvio-signal = "0.4.0"
```

## Quick Example

```rust
use alvio_signal::{create_signaling_router, RoomRegistry};

let registry = RoomRegistry::new(100);
let _app = create_signaling_router(registry, "node-1".to_string());
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
