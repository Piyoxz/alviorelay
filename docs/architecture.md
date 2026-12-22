# AlvioRelay System Architecture

AlvioRelay is a pure-Rust Selective Forwarding Unit (SFU) designed for zero-database self-hosting, sub-microsecond hot-path routing, and process-isolated media egress.

---

## 1. Plane Separation

```text
  ┌────────────────────────────────────────────┐
  │         Control & Signaling Plane          │
  │  alvio-signal (Axum WS, Auth, Rooms REST)  │
  │  alvio-ingress (WHIP / WHEP) • alvio-hooks │
  └─────────────────────┬──────────────────────┘
                        │ Bounded mpsc Channels
                        ▼
  ┌────────────────────────────────────────────┐
  │            Media Hot Path Plane            │
  │  alvio-webrtc (str0m Sans-I/O) • alvio-sfu │
  │  Zero-alloc Bytes • NACK • BWE • SVC       │
  └─────────────────────┬──────────────────────┘
                        │ Non-blocking MediaTap
                        ▼
  ┌────────────────────────────────────────────┐
  │         Egress & Storage Plane             │
  │  NativeWebmMuxer (pure Rust, O(1) RAM)     │
  │  Isolated FFmpeg (MP4 / HLS / RTMP / Grid) │
  │  alvio-storage (LocalStorage / S3)         │
  └────────────────────────────────────────────┘
```

### Key Subsystems

1. **Control & Signaling Plane (`alvio-protocol`, `alvio-signal`, `alvio-hooks`, `alvio-ingress`)**:
   - In-memory lock-free `RoomRegistry` powered by `DashMap`.
   - Constant-time API key and HS256 JWT verification (`AuthVerifier`).
   - Built-in meeting state: roles (`host`, `moderator`, `participant`, `viewer`), room lock, waiting lobby, lobby chat, breakout rooms, live polls, spotlight, pinned announcements, whiteboard history (capped at 500 ops), and E2EE relay.
   - Bounded per-peer outbound channel (`PEER_CHANNEL_CAPACITY = 256`) prevents slow clients from stalling rooms.
   - Native IETF WHIP ingest (`/whip/*`) and WHEP playback (`/whep/*`) wired directly into `MediaBridge`.
2. **Media Hot Path Plane (`alvio-webrtc`, `alvio-sfu`)**:
   - Sans-I/O `str0m` DTLS/SRTP/ICE transport behind `AlvioTransport` with extended `u64` SRTP sequence tracking across `65535` wraparound.
   - Reference-counted `bytes::Bytes` RTP forwarding with per-SSRC quality tracking (48 kHz audio / 90 kHz video).
   - 3-tier simulcast (`q`/`h`/`f`), Dynacast, keyframe-safe VP8/H.264 detection, dependency-safe VP9/AV1 `SvcLayerFilter`, NACK ring buffer, RFC 6464 `ActiveSpeakerDetector`, and lock-free `RoomPipe` for multi-node cascading.
3. **Egress & Storage Plane (`alvio-egress`, `alvio-storage`)**:
   - **Hybrid engine**: pure-Rust `NativeWebmMuxer` (file-streaming, O(1) RAM, zero FFmpeg) for single-stream WebM, plus process-isolated `FfmpegSupervisor` (`kill_on_drop(true)`, background stderr drain) for MP4, HLS, RTMP live push, and Grid/Speaker compositing.
   - Traversal-hardened `LocalStorage` rejecting `..`, backslashes, control chars, and symlink escapes.
4. **Audio DSP (`alvio-audio`)**:
   - Pure-Rust RNNoise (`nnnoiseless`) studio voice pipeline: HPF → RNNoise + VAD (with RMS energy fallback) → noise gate → AGC/compressor/limiter → RFC 6464 meter.
5. **Observability & Scaling (`alvio-observe`, `alvio-cluster`)**:
   - Lock-free atomic Prometheus metrics (`/metrics`), `/health`, `/ready`, `/api/sfu/stats`.
   - Deterministic FNV-1a consistent hashing, node heartbeats with staleness eviction, and graceful drain mode.

---

## 2. Client Ecosystem

| Target Platform | Stack | Guide |
| :--- | :--- | :--- |
| **Web Browser** | `@alviorelay/client` (TypeScript, WebRTC, WebCrypto E2EE, MediaPipe AR, WebAudio Worklet) | [clients/web.md](clients/web.md) |
| **Cross-Platform Native Engine** | `alvio-client-core` (Rust + C-ABI FFI `alvio_client_*`) | [CRATES_GUIDE.md](CRATES_GUIDE.md) |
| **Windows / macOS / Linux / Mobile / Hybrid** | Native SDK integration guides | [docs/README.md](README.md) |
