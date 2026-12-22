# alvio-ingress

> **IETF WHIP ingest (`/whip/*`) and WHEP playback (`/whep/*`) routers for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-ingress.svg)](https://crates.io/crates/alvio-ingress)
[![docs.rs](https://docs.rs/alvio-ingress/badge.svg)](https://docs.rs/alvio-ingress)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Broadcast ingest & sub-second viewer playback crate wired into `alvio-relay`. For the runnable server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. Full setup: **[WHIP & WHEP Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/whip-guide.md)**.

## Endpoints

- **WHIP** (OBS/vMix/FFmpeg ingest):
  - `POST /whip/{room_id}` (`application/sdp` → `201 Created`, `Location: /whip/resource/{id}`)
  - `PATCH /whip/resource/{resource_id}` (`application/trickle-ice-sdpfrag` → `204 No Content`)
  - `DELETE /whip/resource/{resource_id}`
- **WHEP** (Viewer playback):
  - `POST /whep/{room_id}` (`application/sdp` → `201 Created`, `Location: /whep/resource/{id}`)
  - `PATCH /whep/resource/{resource_id}` (`application/trickle-ice-sdpfrag` → `204 No Content`)
  - `DELETE /whep/resource/{resource_id}`

Both support constant-time Bearer token auth, CORS preflight, and direct `MediaBridge` integration.

## Installation

```toml
[dependencies]
alvio-ingress = "0.4.0"
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
