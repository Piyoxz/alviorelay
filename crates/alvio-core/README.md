# alvio-core

> **Core domain types, configuration loader, and typed errors for the AlvioRelay WebRTC SFU.**

[![crates.io](https://img.shields.io/crates/v/alvio-core.svg)](https://crates.io/crates/alvio-core)
[![docs.rs](https://docs.rs/alvio-core/badge.svg)](https://docs.rs/alvio-core)
[![MSRV](https://img.shields.io/badge/rust-1.80%2B-orange.svg)](https://www.rust-lang.org)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

`alvio-core` is the foundational crate of [AlvioRelay](https://github.com/Piyoxz/alviorelay), providing safe, minimal-dependency domain primitives shared across signaling servers, SFUs, ingress/egress workers, and client SDKs.

---

## Why `alvio-core`?

- **`#![forbid(unsafe_code)]`**: Pure safe Rust with strict public API documentation (`#![warn(missing_docs)]`).
- **Lightweight & Modular**: Only `serde` and `thiserror` are required; TOML config loading (`config`) and UUID generation (`uuid`) are optional Cargo features.
- **Typed Domain Identifiers**: `RoomId`, `PeerId`, `TrackId`, `SessionId`, and `NodeId` with `try_new()`, `try_new_url_safe()`, `is_url_safe()`, `validate()`, transparent serde, and `Borrow<str>` for zero-allocation `HashMap` lookups by `&str`.
- **Codecs, Simulcast & Media Primitives**: `AudioCodec`, `VideoCodec`, `SimulcastProfile`, `StreamKind`, `StreamLayer` (with WebRTC RID `"q"`/`"h"`/`"f"` mapping, `step_up`/`step_down`, and `for_bitrate`), `ConnectionState`, and strictly validated `IceServerConfig`.
- **Secret-Redacting `Debug` & `.redacted()`**: `IceServerConfig::credential`, `AuthConfig::secret_key`, `IngressConfig::bearer_token`, and `WebhooksConfig::secret` print as `"[REDACTED]"` and can be safely exported via `.redacted()`.
- **Hardened Config & Env Overrides**: Parse `alvio-relay.toml`, apply `ALVIO_*` environment overrides (ignoring blank values, trimming non-secret strings, rejecting malformed numbers/booleans), and report every issue via `validate_all()`.
- **HTTP-Ready Error Taxonomy**: `#[non_exhaustive]` `AlvioError` with stable error codes, `http_status_code()`, `is_retryable()`, `is_client_error()`, `is_server_error()`, `is_not_found()`, and `ErrorResponse` JSON envelopes.

---

## Installation

```toml
[dependencies]
alvio-core = "0.2"
```

Types-only (no `toml` dependency):

```toml
[dependencies]
alvio-core = { version = "0.2", default-features = false }
```

With random UUID-backed identifier helpers (`RoomId::generate()`, etc.):

```toml
[dependencies]
alvio-core = { version = "0.2", features = ["uuid"] }
```

---

## Feature Flags

| Feature | Default | Enables |
| :--- | :--- | :--- |
| `config` | Yes | `alvio_core::config` module (`AlvioConfig` TOML loader, env overrides, validation) |
| `uuid` | No | `generate()` constructors on `RoomId`, `PeerId`, `TrackId`, `SessionId`, and `NodeId` |

---

## Quick Example

```rust
use alvio_core::{
    AlvioConfig, AlvioError, IceServerConfig, PeerId, RoomId, StreamKind, StreamLayer, TrackId,
};
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Validated, URL-safe domain IDs with zero-allocation HashMap lookup
    let room = RoomId::try_new_url_safe("engineering-sync")?;
    let peer = PeerId::try_new("alice")?;
    let track = TrackId::try_new("camera-main")?;

    let mut rooms: HashMap<RoomId, Vec<(PeerId, TrackId)>> = HashMap::new();
    rooms.insert(room.clone(), vec![(peer, track)]);
    assert!(rooms.get("engineering-sync").is_some());

    // 2. Stream enums, codecs & simulcast RID helpers
    let kind: StreamKind = "screen_audio".parse()?;
    assert_eq!(kind.as_str(), "screen_audio");
    assert_eq!(StreamLayer::from_rid("h"), Some(StreamLayer::Medium));
    assert_eq!(StreamLayer::for_bitrate(600_000, 300_000, 1_000_000), StreamLayer::Medium);
    assert_eq!(StreamLayer::High.step_down(), Some(StreamLayer::Medium));

    // 3. Validated ICE server config (credential redacted in Debug output)
    let turn = IceServerConfig::turn("turns:turn.example.com:5349?transport=tcp", "alice", "secret");
    turn.validate()?;

    // 4. Load & validate TOML config (use `validate_all()` to collect all issues at once)
    let config = AlvioConfig::load_from_str(
        r#"
[server]
node_id = "edge-01"
http_port = 7880

[rtc]
udp_port = 7882
"#,
    )?;
    assert!(config.validate_all().is_empty());
    let _safe_export = config.redacted().to_toml_string()?;
    println!("HTTP listening on {}", config.http_socket_addr()?);

    // 5. HTTP-ready structured errors
    let err = AlvioError::RoomFull(room);
    assert_eq!(err.http_status_code(), 409);
    assert!(!err.is_retryable());
    let _resp = err.to_response();

    Ok(())
}
```

Run the bundled example:

```bash
cargo run -p alvio-core --example basic
```

---

## Environment Variables (`config` feature)

`AlvioConfig::load_from_file`, `load_from_file_or_default`, `from_env`, and `apply_env_overrides` recognize:

| Variable | Field |
| :--- | :--- |
| `ALVIO_NODE_ID` | `server.node_id` |
| `ALVIO_BIND_ADDRESS` | `server.bind_address` |
| `ALVIO_HTTP_PORT` | `server.http_port` and `server.ws_port` |
| `ALVIO_WS_PORT` | `server.ws_port` |
| `ALVIO_LOG_LEVEL` | `server.log_level` |
| `ALVIO_RTC_UDP_PORT` | `rtc.udp_port` |
| `ALVIO_RTC_TCP_PORT` | `rtc.tcp_port` |
| `ALVIO_RTC_USE_EXTERNAL_IP` | `rtc.use_external_ip` |
| `ALVIO_RTC_EXTERNAL_IP` | `rtc.external_ip` (also sets `use_external_ip = true`) |
| `ALVIO_ROOM_EMPTY_TIMEOUT_SECS` | `room.empty_timeout_secs` |
| `ALVIO_ROOM_MAX_PEERS` | `room.max_peers_per_room` |
| `ALVIO_ROOM_ENABLE_DATA_CHANNELS` | `room.enable_data_channels` |
| `ALVIO_AUTH_PROVIDER` | `auth.provider` |
| `ALVIO_AUTH_SECRET_KEY` | `auth.secret_key` |
| `ALVIO_EGRESS_ENABLED` | `egress.enabled` |
| `ALVIO_STORAGE_BACKEND` | `egress.storage_backend` |
| `ALVIO_STORAGE_PATH` | `egress.local_storage_dir` |
| `ALVIO_INGRESS_ENABLED` | `ingress.enabled` |
| `ALVIO_INGRESS_WHIP_PORT` | `ingress.whip_port` |
| `ALVIO_INGRESS_BEARER_TOKEN` | `ingress.bearer_token` |
| `ALVIO_WEBHOOKS_ENABLED` | `webhooks.enabled` |
| `ALVIO_WEBHOOK_URL` | `webhooks.endpoint_url` |
| `ALVIO_WEBHOOK_SECRET` | `webhooks.secret` |

---

## License

Dual-licensed under either of:
- [Apache License, Version 2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE)
- [MIT License](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)
