# alvio-core

> **Foundation domain types, TOML/env config loader, and HTTP-ready errors for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-core.svg)](https://crates.io/crates/alvio-core)
[![docs.rs](https://docs.rs/alvio-core/badge.svg)](https://docs.rs/alvio-core)
[![MSRV](https://img.shields.io/badge/rust-1.80%2B-orange.svg)](https://www.rust-lang.org)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Found `alvio-core` on crates.io? This is the **shared types & config library** — not the runnable server. To run the full WebRTC SFU server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See the full 14-crate map in **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** or Bahasa Indonesia walkthrough in **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

---

## Features

- **`#![forbid(unsafe_code)]`** and `#![warn(missing_docs)]`.
- **Typed Domain IDs**: `RoomId`, `PeerId`, `TrackId`, `SessionId`, `NodeId` (`try_new`, `try_new_url_safe`, `Borrow<str>` for zero-alloc lookups).
- **Media Primitives**: `AudioCodec`, `VideoCodec`, `SimulcastProfile`, `StreamKind`, `StreamLayer` (`"q"`/`"h"`/`"f"` RID mapping), `ConnectionState`, `IceServerConfig`.
- **Hardened Config (`config` feature)**: `AlvioConfig` TOML loader, `ALVIO_*` env overrides, `validate_all()`, and secret-redacting `Debug` / `.redacted()`.
- **Structured Errors**: `#[non_exhaustive]` `AlvioError` with `http_status_code()`, `is_retryable()`, and `ErrorResponse`.

## Installation

```toml
[dependencies]
alvio-core = "0.4.0"
```

Types only (no `toml` dep):

```toml
[dependencies]
alvio-core = { version = "0.4.0", default-features = false }
```

## Quick Example

```rust
use alvio_core::{AlvioConfig, PeerId, RoomId, StreamLayer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let room = RoomId::try_new_url_safe("engineering-sync")?;
    let _peer = PeerId::try_new("alice")?;
    assert_eq!(StreamLayer::from_rid("h"), Some(StreamLayer::Medium));

    let config = AlvioConfig::load_from_str("[server]\nnode_id = \"edge-01\"\nhttp_port = 7880\n")?;
    assert!(config.validate_all().is_empty());
    println!("{room} -> {}", config.http_socket_addr()?);
    Ok(())
}
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
