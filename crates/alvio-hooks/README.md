# alvio-hooks

> **Async HMAC-SHA256 webhook dispatcher and signature verifier for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-hooks.svg)](https://crates.io/crates/alvio-hooks)
[![docs.rs](https://docs.rs/alvio-hooks/badge.svg)](https://docs.rs/alvio-hooks)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Event delivery subsystem for room, peer, track, and egress recording events. For the full server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. Full verification guide: **[Webhooks Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/webhooks-guide.md)**.

## Features

- Bounded async queue (`4096`) with `Semaphore(16)` concurrency limit and 3x exponential backoff retries on 5xx/network errors.
- Headers: `Alvio-Event-Id`, `Alvio-Timestamp`, `Alvio-Signature: sha256=<hex>` over `{timestamp}.{raw_body}`.
- Replay protection via `WebhookSigner::DEFAULT_TOLERANCE_SECS` (`300s`).
- Events: `room_created`, `room_destroyed`, `peer_joined`, `peer_left`, `track_published`, `track_unpublished`, `recording_started`, `recording_completed`, `egress_failed`.

## Installation

```toml
[dependencies]
alvio-hooks = "0.4.0"
```

## Quick Example

```rust
use alvio_hooks::WebhookSigner;

let signer = WebhookSigner::new("my_secret")?;
let payload = br#"{"event":"room_created"}"#;
let sig = signer.sign(1_700_000_000, payload)?;
assert!(sig.starts_with("sha256="));
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
