# alvio-relay

> **Primary self-hosted WebRTC SFU server daemon and CLI for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-relay.svg)](https://crates.io/crates/alvio-relay)
[![docs.rs](https://docs.rs/alvio-relay/badge.svg)](https://docs.rs/alvio-relay)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** This is the **main runnable server binary** uniting all AlvioRelay crates (signaling, SFU, REST admin APIs, WHIP/WHEP, hybrid egress, webhooks, and Prometheus metrics). Start here if you want to run a server! Guides: **[Getting Started](https://github.com/Piyoxz/alviorelay/blob/main/docs/GETTING_STARTED.md)** • **[Panduan Indonesia](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)** • **[API Reference](https://github.com/Piyoxz/alviorelay/blob/main/docs/API_REFERENCE.md)**.

## CLI Commands

```bash
# Diagnose CPU cores, TCP/UDP ports, FFmpeg/ffprobe, and quickstart URLs
alvio-relay doctor

# Validate alvio-relay.toml and ALVIO_* env overrides
alvio-relay check

# Start the server (HTTP/WS/API on :7880, WebRTC UDP on :7882)
alvio-relay start --port 7880

# Display redacted effective config JSON
alvio-relay config

# Mint an HS256 JWT access token
alvio-relay token --room team-sync --sub user-1 --name Alice --role host

# Display version & build architecture
alvio-relay version
```

## Mounted Endpoints

| Path | Auth (when enabled) | Purpose |
| :--- | :--- | :--- |
| `/ws` | Token in `connect` message | WebSocket JSON v1 signaling |
| `/api/rooms`, `/api/rooms/{id}/*`, `/api/tokens` | Admin (Bearer JWT host/mod or API key) | Room management & JWT minting |
| `/api/egress/*` | Admin | Hybrid pure-Rust WebM + isolated FFmpeg MP4/HLS/RTMP |
| `/api/sfu/stats` | Admin | Live SFU engine JSON stats |
| `/metrics` | Admin | Prometheus OpenMetrics |
| `/whip/*`, `/whep/*` | Ingress Bearer token (if set) | WHIP ingest & WHEP playback (`ingress.enabled = true`) |
| `/health`, `/ready` | Public | Liveness & readiness probes |

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
