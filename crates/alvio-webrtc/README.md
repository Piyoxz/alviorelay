# alvio-webrtc

> **Sans-I/O `str0m` WebRTC transport wrapper and RTP packet parser for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-webrtc.svg)](https://crates.io/crates/alvio-webrtc)
[![docs.rs](https://docs.rs/alvio-webrtc/badge.svg)](https://docs.rs/alvio-webrtc)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Low-level ICE/DTLS/SRTP/RTP transport layer used by `alvio-sfu` and `alvio-relay`. For the runnable server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)** and **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Features

- Sans-I/O `str0m` state machine behind `AlvioTransport` (ICE, DTLS, SRTP, BWE enabled).
- Extended `u64` sequence tracking in `write_rtp` to preserve SRTP ROC across `65535` wraparound.
- Safe RTP header extension (`X=1`) parsing and padding (`P=1`) stripping in `AlvioRtpPacket`.
- Surfacing `Event::Closed` as transport disconnect for clean peer eviction.

## Installation

```toml
[dependencies]
alvio-webrtc = "0.4.0"
```

## Quick Example

```rust
use alvio_webrtc::AlvioRtpPacket;

let raw = [0x80u8, 96, 0, 1, 0, 0, 0, 10, 0, 0, 0, 42, 0xaa, 0xbb];
let pkt = AlvioRtpPacket::parse(&raw).unwrap();
assert_eq!(pkt.header.ssrc, 42);
assert_eq!(pkt.header.sequence_number, 1);
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
