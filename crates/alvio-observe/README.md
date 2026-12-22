# alvio-observe

> **Lock-free Prometheus metrics, structured tracing, and health probes for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-observe.svg)](https://crates.io/crates/alvio-observe)
[![docs.rs](https://docs.rs/alvio-observe/badge.svg)](https://docs.rs/alvio-observe)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Telemetry and Kubernetes health handlers (`/health`, `/ready`, `/metrics`). For the full server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Observability Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/observability.md)** and **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)**.

## Installation

```toml
[dependencies]
alvio-observe = "0.4.0"
```

## Exported Metrics

- Counters: `alvio_packets_in_total`, `alvio_packets_out_total`, `alvio_packets_dropped_total`, `alvio_bytes_in_total`, `alvio_bytes_out_total`, `alvio_nack_requests_total`, `alvio_pli_requests_total`, `alvio_data_packets_total`, `alvio_webhooks_dispatched_total`, `alvio_webhooks_delivered_total`.
- Gauges: `alvio_rooms_active`, `alvio_peers_active`, `alvio_tracks_active`, `alvio_recordings_active`, `alvio_whip_sessions_active`.

## Quick Example

```rust
use alvio_observe::{get_metrics, init_telemetry};

init_telemetry("info")?;
get_metrics().record_packet_in(1200);
let prom = get_metrics().render_prometheus();
assert!(prom.contains("alvio_packets_in_total"));
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
