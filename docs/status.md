# AlvioRelay Feature Status

Status labels:
- `IMPLEMENTED`: Built, wired, and covered by tests.
- `LIBRARY_READY`: Implemented as a modular crate API, ready for integration.

| Subsystem | Feature | Status | Notes |
| :--- | :--- | :--- | :--- |
| **Core** | `alvio-core` (`#![forbid(unsafe_code)]`, config, errors, typed IDs) | `IMPLEMENTED` | TOML + `ALVIO_*` env overrides, secret redaction |
| **CLI** | `alvio-relay` (`start`, `check`, `doctor`, `config`, `token`, `version`) | `IMPLEMENTED` | Port/FFmpeg/CPU diagnostics built in |
| **REST API** | `/api/rooms/*` (list, peers, kick, mute, lock) & `/api/tokens` | `IMPLEMENTED` | Protected by `require_admin_auth` when auth enabled |
| **Signaling** | WebSocket JSON v1 (`alvio-protocol` + `alvio-signal`) | `IMPLEMENTED` | Bounded channels, JWT/API-key auth |
| **WebRTC** | Sans-I/O `str0m` (`AlvioTransport`), DTLS/SRTP, BWE, `u64` ROC seq | `IMPLEMENTED` | `alvio-webrtc` |
| **SFU** | Zero-alloc RTP routing, NACK, PLI/FIR, Dynacast, Simulcast, Active Speaker | `IMPLEMENTED` | `alvio-sfu` |
| **SFU** | VP9/AV1 `SvcLayerFilter` (spatial/temporal) | `LIBRARY_READY` | `crates/alvio-sfu/src/svc.rs` |
| **SFU / Cluster** | Lock-free multi-node `RoomPipe` | `LIBRARY_READY` | `crates/alvio-sfu/src/pipe.rs` |
| **Audio AI** | Pure-Rust RNNoise (`nnnoiseless`), HPF, gate, AGC, limiter, VAD | `IMPLEMENTED` | `alvio-audio` + WebAudio worklet fallback |
| **Ingress / Egress** | Native IETF WHIP (`/whip/*`) & WHEP (`/whep/*`) | `IMPLEMENTED` | Wired to `MediaBridge`, bearer auth, trickle ICE |
| **Egress** | Hybrid pure-Rust `NativeWebmMuxer` (O(1) RAM) | `IMPLEMENTED` | Zero FFmpeg required for WebM |
| **Egress** | Isolated FFmpeg MP4 / HLS / **RTMP Live Push** + Grid/Speaker layouts | `IMPLEMENTED` | Separate OS process, `kill_on_drop(true)` |
| **Storage** | `LocalStorage` (path-traversal hardened) & `StorageBackend` trait | `IMPLEMENTED` | `alvio-storage` |
| **Meeting Suite** | Lock room, Lobby, Approve/Reject, Kick, Mute, Role update | `IMPLEMENTED` | Server + Web SDK + Demo UI |
| **Meeting Suite** | Breakout rooms + host broadcast + recall | `IMPLEMENTED` | Server + Web SDK + Demo UI |
| **Meeting Suite** | Live Polls, Host Spotlight, Pinned Announcements, Lobby Chat | `IMPLEMENTED` | Server + Web SDK + Demo UI (Polls/Spotlight/Pins) |
| **Meeting Suite** | Zero-knowledge E2EE chat & SFrame media frame hook | `IMPLEMENTED` | AES-256-GCM + PBKDF2-SHA256 |
| **Meeting Suite** | Collaborative Whiteboard (pen, highlighter, line, rect, circle, text, laser, undo, clear, PNG) | `IMPLEMENTED` | Server snapshot sync + Web SDK + Demo UI |
| **Meeting Suite** | Live Subtitles / CC + `.SRT` & `.TXT` transcript export | `IMPLEMENTED` | Web Speech API + external STT hook |
| **Hooks** | Async HMAC-SHA256 webhooks (`Alvio-Signature`, `Alvio-Timestamp`) | `IMPLEMENTED` | `Semaphore(16)`, retry w/ backoff |
| **Observability** | Prometheus `/metrics`, `/health`, `/ready`, `/api/sfu/stats` | `IMPLEMENTED` | Lock-free atomics (`alvio-observe`) |
| **Cluster** | FNV-1a consistent hashing, heartbeat staleness, graceful drain | `IMPLEMENTED` | `alvio-cluster` |
| **Native FFI** | `alvio-client-core` + C-ABI `alvio_client_*` | `IMPLEMENTED` | Safe event pump & runtime cleanup |
| **Web SDK** | `@alviorelay/client` v0.4.0 + Interactive Demo UI | `IMPLEMENTED` | `tsc` + 10/10 Node tests |
