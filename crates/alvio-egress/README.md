# alvio-egress

> **Hybrid pure-Rust WebM muxer and process-isolated FFmpeg supervisor (MP4, HLS, RTMP, Grid/Speaker layouts).**

[![crates.io](https://img.shields.io/crates/v/alvio-egress.svg)](https://crates.io/crates/alvio-egress)
[![docs.rs](https://docs.rs/alvio-egress/badge.svg)](https://docs.rs/alvio-egress)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Recording & RTMP live broadcast plane used by `alvio-relay`. For the full server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** and **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Features

- **Pure-Rust `NativeWebmMuxer`**: File-streaming O(1) RAM WebM recording with **zero FFmpeg dependency**.
- **Isolated `FfmpegSupervisor`**: Separate OS process (`kill_on_drop(true)`, background stderr drain) supporting `Mp4`, `Hls` (segments uploaded & cleaned), and **`Rtmp`** live push.
- **Compositor Layouts**: `Single`, `Grid` (1–9 peers), and `Speaker` spotlight filter builders.
- Non-blocking `MediaTap` keeps the SFU hot path isolated from encoder crashes.

## Installation

```toml
[dependencies]
alvio-egress = "0.4.0"
```

## Quick Example

```rust
use alvio_egress::{compute_grid_geometry, OutputFormat};

let grid = compute_grid_geometry(4, 1280, 720);
assert_eq!(grid.tiles.len(), 4);
assert_eq!(OutputFormat::Rtmp.extension(), "flv");
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
