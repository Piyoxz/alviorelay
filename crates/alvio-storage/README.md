# alvio-storage

> **Async storage backend trait and path-traversal-hardened `LocalStorage` for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-storage.svg)](https://crates.io/crates/alvio-storage)
[![docs.rs](https://docs.rs/alvio-storage/badge.svg)](https://docs.rs/alvio-storage)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Storage abstraction used by `alvio-egress` and `alvio-relay`. For the runnable server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** and **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Features

- Async `StorageBackend` trait (`put`, `get`, `exists`, `delete`).
- `LocalStorage` rejects empty paths, `\0`, `\`, control chars, `..`, root/prefix paths, and symlink escapes via `canonicalize`.
- Uses async `tokio::fs::try_exists`.

## Installation

```toml
[dependencies]
alvio-storage = "0.4.0"
```

## Quick Example

```rust
use alvio_storage::{LocalStorage, StorageBackend};
use bytes::Bytes;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let storage = LocalStorage::new("./recordings");
    storage.put("room-alpha/clip.webm", Bytes::from_static(b"data")).await?;
    assert!(storage.exists("room-alpha/clip.webm").await?);
    Ok(())
}
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
