<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/banner-light.svg">
    <img src="assets/banner-dark.svg" alt="AlvioRelay — Rust-Native WebRTC SFU" width="100%" />
  </picture>
</p>

# AlvioRelay

> **High-performance, self-hosted, pure-Rust WebRTC Selective Forwarding Unit (SFU) and full-featured real-time media platform.**

[![Crates.io (alvio-core)](https://img.shields.io/crates/v/alvio-core.svg?label=alvio-core)](https://crates.io/crates/alvio-core)
[![Crates.io (alvio-relay)](https://img.shields.io/crates/v/alvio-relay.svg?label=alvio-relay)](https://crates.io/crates/alvio-relay)
[![Crates.io (alvio-audio)](https://img.shields.io/crates/v/alvio-audio.svg?label=alvio-audio)](https://crates.io/crates/alvio-audio)
[![Crates.io (alvio-sfu)](https://img.shields.io/crates/v/alvio-sfu.svg?label=alvio-sfu)](https://crates.io/crates/alvio-sfu)
[![CI Status](https://github.com/Piyoxz/alviorelay/actions/workflows/ci.yml/badge.svg)](https://github.com/Piyoxz/alviorelay/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](https://www.rust-lang.org)

AlvioRelay runs as a **single Rust binary with zero mandatory database** (no Redis, PostgreSQL, or Node.js runtime needed). It combines a Sans-I/O `str0m` WebRTC SFU, native WHIP ingest & WHEP playback, hybrid pure-Rust WebM + isolated FFmpeg MP4/HLS/RTMP egress, RNNoise studio voice DSP, live captions, E2EE chat & SFrame media, collaborative whiteboard, breakout rooms, live polls, spotlight, pinned announcements, and Prometheus telemetry.

> **Baca dalam Bahasa Indonesia?** Lihat **[docs/PANDUAN_INDONESIA.md](docs/PANDUAN_INDONESIA.md)** — panduan pemula dari nol sampai production.

---

## Start Here — 3 Ways to Use AlvioRelay

| I want to... | Use this | Command / Link |
| :--- | :--- | :--- |
| **1. Run a self-hosted SFU server** | `alvio-relay` (server binary) | `cargo run -p alvio-relay -- doctor` then `cargo run -p alvio-relay -- start` |
| **2. Connect a web app / try the meeting UI** | `@alviorelay/client` & `clients/web/demo` | **[Getting Started](docs/GETTING_STARTED.md)** • **[Web SDK Guide](docs/clients/web.md)** |
| **3. Embed Rust crates in my own project** | 13 modular crates (`alvio-core`, `alvio-sfu`, `alvio-audio`, ...) | **[Crates Guide](docs/CRATES_GUIDE.md)** |

### Found `alvio-core` on crates.io?

`alvio-core` is **not** the runnable media server — it is the lightweight, `#![forbid(unsafe_code)]` foundation library holding shared domain IDs (`RoomId`, `PeerId`, `TrackId`), codec/simulcast types, `AlvioConfig` TOML/env loader, and HTTP-ready errors (`AlvioError`).

- Want the **server executable**? Install or run **`alvio-relay`**.
- Want **just the SFU router**? Use **`alvio-sfu`** (+ **`alvio-webrtc`**).
- Want **pure-Rust RNNoise noise suppression**? Use **`alvio-audio`**.
- Want **the full map of all 14 crates**? See the [Ecosystem Map](#14-crate-ecosystem-map) below or **[docs/CRATES_GUIDE.md](docs/CRATES_GUIDE.md)**.

---

## Architectural Comparison

| Capability | AlvioRelay | LiveKit | Mediasoup |
| :--- | :--- | :--- | :--- |
| **Core Language** | **100% Pure Rust** | Go | C++ worker + Node.js |
| **WebRTC I/O Model** | **Sans-I/O (`str0m`)** | Socket I/O (Pion) | libuv C++ worker |
| **Mandatory Database / Redis** | **None (in-memory `DashMap`)** | Redis for multi-node | None (app-managed) |
| **Hot Path Memory** | **Zero-alloc `Bytes` fan-out** | Go GC heap | Node/C++ IPC bridge |
| **WHIP Ingest + WHEP Playback** | **Both built-in (`/whip`, `/whep`)** | Separate Ingress service | Custom pipeline |
| **Recording & RTMP Live Push** | **Hybrid pure-Rust WebM + isolated FFmpeg MP4/HLS/RTMP + Grid/Speaker layout** | Separate Egress (Chromium + GStreamer) | Custom FFmpeg/GStreamer |
| **Room Admin & Token REST API** | **Built-in (`/api/rooms/*`, `/api/tokens`)** | Built-in Twirp API | Build it yourself |
| **Meeting Suite Built-in** | **Lobby, Kick/Mute/Lock, Breakout Rooms, Live Polls, Spotlight, Pinned Announcements, Lobby Chat, Whiteboard, Captions/SRT, E2EE Chat + SFrame** | Partial (mostly app-layer) | Build it yourself |
| **SVC & Simulcast** | **3-tier Simulcast (`q`/`h`/`f`), Dynacast & dependency-safe VP9/AV1 `SvcLayerFilter`** | Yes | Yes |
| **Multi-Node Distribution** | **`alvio-cluster` (FNV-1a consistent hash, drain) + lock-free `RoomPipe`** | Redis pub/sub | Manual `PipeTransport` |
| **Diagnostics CLI** | **`alvio-relay doctor` & `check`** | Separate CLI | None |
| **Observability** | **Built-in `/metrics` (Prometheus), `/health`, `/ready`, `/api/sfu/stats`** | Built-in | Custom exporter |

---

## Quickstart in 60 Seconds

### Option A — Cargo (Source)

Requires **Rust 1.80+**.

```bash
git clone https://github.com/Piyoxz/alviorelay.git
cd alviorelay

cargo run -p alvio-relay -- doctor
cargo run -p alvio-relay -- check
cargo run -p alvio-relay -- start
```

Verify the server is live:

```bash
curl http://localhost:7880/health
curl http://localhost:7880/ready
```

### Option B — Docker Compose (Server + Prometheus + Grafana)

```bash
docker compose up -d
curl http://localhost:7880/health
```

Default ports:
- **Control plane, WebSocket `/ws`, REST API, WHIP/WHEP**: `http://localhost:7880`
- **WebRTC UDP media**: `udp://localhost:7882`
- **Prometheus**: `http://localhost:9090`
- **Grafana**: `http://localhost:3001`

### Option C — Interactive Web Demo

Open the built-in zero-build showcase (works with a live `alvio-relay` server or automatically falls back to Interactive Demo Mode):

```bash
python -m http.server 3000 --directory clients/web/demo
```

Open `http://localhost:3000`. It includes camera/mic controls, screen share, AR/Virtual Background FX, RNNoise Audio Studio, Live Subtitles/CC + `.SRT`/`.TXT` export, Reactions & Raise Hand, Hybrid Egress recording + RTMP live push, Live Polls, Pinned Announcements, Spotlight, Host/Lobby/Breakout Rooms, E2EE Chat, and Collaborative Whiteboard.

---

## 14-Crate Ecosystem Map

| Crate | Version | Role | When to use |
| :--- | :--- | :--- | :--- |
| **`alvio-relay`** | `0.4.0` | Runnable SFU daemon & CLI | Self-hosting the full server (`start`, `check`, `doctor`, `config`, `token`, `version`) |
| **`alvio-core`** | `0.4.0` | Foundation types, `AlvioConfig`, `AlvioError` | Shared across all Rust integrations |
| **`alvio-protocol`** | `0.4.0` | Versioned JSON v1 signaling types (`SignalEnvelope`, `SignalMessage`, `PeerRole`) | Custom signaling clients or servers |
| **`alvio-webrtc`** | `0.4.0` | Sans-I/O `str0m` wrapper (`AlvioTransport`) & RTP parser | Embedding WebRTC DTLS/SRTP/ICE transport |
| **`alvio-sfu`** | `0.4.0` | Zero-alloc `RtpRouter`, NACK, BWE, Dynacast, `ActiveSpeakerDetector`, `SvcLayerFilter`, `RoomPipe` | Building a custom Rust SFU |
| **`alvio-signal`** | `0.4.0` | Axum 0.8 WebSocket handler, `RoomRegistry`, JWT/API-key `AuthVerifier`, polls/breakouts/lobby/whiteboard | Custom signaling gateway |
| **`alvio-audio`** | `0.4.0` | Pure-Rust RNNoise (`nnnoiseless`), HPF, gate, AGC/compressor/limiter, RFC 6464 meter | Studio voice DSP with zero C deps |
| **`alvio-egress`** | `0.4.0` | `NativeWebmMuxer` (pure Rust) + isolated `FfmpegSupervisor` (MP4/HLS/RTMP, grid/speaker layouts) | Recording & RTMP live broadcast |
| **`alvio-ingress`** | `0.4.0` | IETF WHIP ingest (`/whip/*`) & WHEP playback (`/whep/*`) | OBS/FFmpeg ingest & sub-second viewer playback |
| **`alvio-storage`** | `0.4.0` | `StorageBackend` trait + traversal-hardened `LocalStorage` (+ S3-compatible interface) | Storing recorded media assets |
| **`alvio-hooks`** | `0.4.0` | Async `WebhookDispatcher` & `WebhookSigner` (HMAC-SHA256) | Receiving room/peer/recording events |
| **`alvio-observe`** | `0.4.0` | Lock-free atomic `AlvioMetrics`, `/metrics`, `/health`, `/ready` | Telemetry & Kubernetes probes |
| **`alvio-cluster`** | `0.4.0` | FNV-1a consistent hashing, node registry, graceful draining | Multi-node routing |
| **`alvio-client-core`** | `0.4.0` | Cross-platform Rust client engine & C-ABI FFI (`alvio_client_*`) | Desktop/mobile/embedded native apps |

Full decision tree and runnable snippets for every crate: **[docs/CRATES_GUIDE.md](docs/CRATES_GUIDE.md)**.

---

## TypeScript Web SDK Quick Example

Build the SDK locally from `clients/web`:

```bash
cd clients/web
npm install
npm run build
npm test
```

Connect, join, publish with simulcast, and send data messages:

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom({
  iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  opusFec: true,
  opusDtx: true,
});

room.on('connected', ({ peerId, nodeId }) => {
  console.log(`Connected to ${nodeId} as ${peerId}`);
  void room.join('standup-room', 'Alice');
});

room.on('trackSubscribed', ({ track }) => {
  const el = document.createElement(track.kind === 'video' ? 'video' : 'audio');
  el.srcObject = new MediaStream([track]);
  el.autoplay = true;
  if (el instanceof HTMLVideoElement) el.playsInline = true;
  document.body.appendChild(el);
});

room.on('dataReceived', ({ sourcePeerId, payload }) => {
  console.log(`${sourcePeerId}:`, payload);
});

await room.connect('ws://localhost:7880/ws');

const stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: true });
await room.publishTrack(stream.getAudioTracks()[0], { source: 'microphone' });
await room.publishTrack(stream.getVideoTracks()[0], {
  source: 'camera',
  simulcast: true,
  layers: ['low', 'medium', 'high'],
});

await room.sendData('Hello room!', { reliable: true });
room.createPoll('Deploy today?', ['Yes', 'Wait']);
```

---

## Configuration (`alvio-relay.toml`)

Every setting has a safe default and can be overridden via `ALVIO_*` environment variables:

```toml
[server]
node_id = "alvio-node-01"
bind_address = "0.0.0.0"
http_port = 7880
ws_port = 7880
log_level = "info"

[rtc]
udp_port = 7882
tcp_port = 7881
use_external_ip = false
ice_servers = [
    { urls = ["stun:stun.l.google.com:19302"] }
]

[room]
empty_timeout_secs = 300
max_peers_per_room = 100
enable_data_channels = true

[auth]
provider = "no_auth" # "no_auth" | "jwt" | "api_key"
# secret_key = "replace-with-strong-secret"

[egress]
enabled = false
storage_backend = "local" # "local" | "s3"
local_storage_dir = "./recordings"

[ingress]
enabled = false
whip_port = 7885
# bearer_token = "replace-with-ingress-token"

[webhooks]
enabled = false
# endpoint_url = "https://your-api.example/webhooks/alvio"
# secret = "replace-with-webhook-secret"
```

Inspect active redacted configuration with `cargo run -p alvio-relay -- config`, or mint a room JWT with:

```bash
cargo run -p alvio-relay -- token --room standup-room --sub user-1 --name Alice --role host
```

---

## Webhook Verification (HMAC-SHA256)

Every webhook HTTP POST sends these headers:
- `Alvio-Event-Id`: unique event ID (`evt_...`)
- `Alvio-Timestamp`: Unix epoch seconds
- `Alvio-Signature`: `sha256=<hex>` computed as `HMAC-SHA256(secret, "{Alvio-Timestamp}.{raw_body}")`

Verify using the raw request body bytes and reject timestamps older than 300 seconds. Full examples in Node.js, Python, and Rust: **[docs/webhooks-guide.md](docs/webhooks-guide.md)**.

---

## Prometheus Metrics (`/metrics`)

All metrics use lock-free atomics:

| Metric | Type | Description |
| :--- | :--- | :--- |
| `alvio_packets_in_total` | Counter | Total inbound RTP packets received |
| `alvio_packets_out_total` | Counter | Total RTP packets forwarded |
| `alvio_packets_dropped_total` | Counter | Packets dropped due to backpressure/congestion |
| `alvio_bytes_in_total` | Counter | Inbound RTP bytes received |
| `alvio_bytes_out_total` | Counter | Outbound RTP bytes forwarded |
| `alvio_nack_requests_total` | Counter | NACK retransmission requests handled |
| `alvio_pli_requests_total` | Counter | PLI keyframe requests handled |
| `alvio_data_packets_total` | Counter | DataChannel packets routed |
| `alvio_webhooks_dispatched_total` | Counter | Outbound webhooks dispatched |
| `alvio_webhooks_delivered_total` | Counter | Outbound webhooks delivered successfully |
| `alvio_rooms_active` | Gauge | Active rooms in memory |
| `alvio_peers_active` | Gauge | Connected peers across rooms |
| `alvio_tracks_active` | Gauge | Active published tracks |
| `alvio_recordings_active` | Gauge | Active egress recording sessions |
| `alvio_whip_sessions_active` | Gauge | Active WHIP sessions |

When `auth.provider` is `"jwt"` or `"api_key"`, `/metrics`, `/api/sfu/stats`, `/api/rooms/*`, `/api/tokens`, and `/api/egress/*` require `Authorization: Bearer <token>` (or `?token=...`). JWT callers must have `host` or `moderator` role.

---

## Documentation Index

- **[Getting Started (English)](docs/GETTING_STARTED.md)** — Zero-to-live walkthrough
- **[Panduan Pemula (Bahasa Indonesia)](docs/PANDUAN_INDONESIA.md)** — Tutorial lengkap berbahasa Indonesia
- **[Crates Guide](docs/CRATES_GUIDE.md)** — Decision tree & code examples for all 14 Rust crates
- **[API Reference](docs/API_REFERENCE.md)** — REST, WHIP/WHEP, and every WebSocket `SignalMessage`
- **[Documentation Hub](docs/README.md)** — Architecture, deployment, observability, webhooks, and client guides

---

## License

Dual-licensed under either of:
- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT License](LICENSE-MIT)
