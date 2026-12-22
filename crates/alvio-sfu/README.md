# alvio-sfu

> **Zero-alloc Selective Forwarding Unit (SFU) hot-path RTP router, NACK, BWE, Dynacast, SVC filter, and RoomPipe.**

[![crates.io](https://img.shields.io/crates/v/alvio-sfu.svg)](https://crates.io/crates/alvio-sfu)
[![docs.rs](https://docs.rs/alvio-sfu/badge.svg)](https://docs.rs/alvio-sfu)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Pure media forwarding engine paired with `alvio-webrtc`. For the full server binary, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** and **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Features

- Zero-allocation `bytes::Bytes` RTP fan-out with extended `AtomicU64` sequence rewriting (`RtpRouter`).
- Wrap-safe `NackBuffer` & `NackGenerator`, throttled `KeyframeController` (PLI/FIR).
- `BweController`, `DynacastController`, 3-tier `LayerSelector` (`q`/`h`/`f`), and `ActiveSpeakerDetector`.
- Dependency-safe VP9/AV1 **`SvcLayerFilter`** (`spatial` + `temporal`).
- Bounded lock-free multi-node cascade **`RoomPipe`**.
- `RtpQualityTracker` and ITU-T G.107 MOS scoring (`compute_mos`, `classify_quality`).

## Installation

```toml
[dependencies]
alvio-sfu = "0.4.0"
```

## Quick Example

```rust
use alvio_sfu::{SvcLayerFilter, SvcLayerTarget, SvcPacketDescriptor};

let mut filter = SvcLayerFilter::new(SvcLayerTarget { spatial: 0, temporal: 2 });
assert!(filter.should_forward(SvcPacketDescriptor {
    spatial: 0,
    temporal: 1,
    is_keyframe: false,
    is_end_of_frame: true,
}));
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
