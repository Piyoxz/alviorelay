# AlvioRelay Crates Guide

AlvioRelay is organized as a **14-crate Cargo workspace**. Use the decision tree below to pick only what you need.

> **New here?** Start with **[GETTING_STARTED.md](GETTING_STARTED.md)** or **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)**.

---

## Quick Decision Tree

1. **Want to run a ready-to-use WebRTC SFU server?** → Use **`alvio-relay`**.
2. **Want only the config, IDs, codecs, and error types?** → Use **`alvio-core`**.
3. **Want pure-Rust RNNoise noise suppression?** → Use **`alvio-audio`**.
4. **Want to build your own Rust signaling server?** → Use **`alvio-protocol` + `alvio-signal`**.
5. **Want to build your own custom Rust SFU media plane?** → Use **`alvio-webrtc` + `alvio-sfu`**.
6. **Want recording (pure-Rust WebM or isolated FFmpeg MP4/HLS/RTMP)?** → Use **`alvio-egress` + `alvio-storage`**.
7. **Want WHIP ingest or WHEP playback?** → Use **`alvio-ingress`**.
8. **Want HMAC-signed webhooks?** → Use **`alvio-hooks`**.
9. **Want Prometheus `/metrics` & `/health`/`/ready`?** → Use **`alvio-observe`**.
10. **Want multi-node placement & graceful draining?** → Use **`alvio-cluster`**.
11. **Want a native desktop/mobile/embedded client (or C FFI)?** → Use **`alvio-client-core`**.

---

## 1. `alvio-relay` (`0.4.0`) — Server Binary & CLI

Primary executable daemon wiring signaling, SFU, REST APIs, egress, ingress, hooks, and metrics together.

```bash
cargo run -p alvio-relay -- doctor
cargo run -p alvio-relay -- check
cargo run -p alvio-relay -- start --port 7880
cargo run -p alvio-relay -- token --room demo --sub u1 --name Alice --role host
```

## 2. `alvio-core` (`0.4.0`) — Shared Types, Config & Errors

`#![forbid(unsafe_code)]`, minimal deps (`config` feature on by default, optional `uuid` feature).

```rust
use alvio_core::{AlvioConfig, PeerId, RoomId, StreamLayer};

fn main() -> alvio_core::AlvioResult<()> {
    let room = RoomId::try_new_url_safe("daily-standup")?;
    let _peer = PeerId::try_new("alice")?;
    assert_eq!(StreamLayer::from_rid("h"), Some(StreamLayer::Medium));

    let cfg = AlvioConfig::load_from_str("[server]\nnode_id = \"edge-1\"\n")?;
    assert!(cfg.validate_all().is_empty());
    println!("{room} on {}", cfg.http_socket_addr()?);
    Ok(())
}
```

## 3. `alvio-audio` (`0.4.0`) — Pure-Rust Studio Voice DSP & RNNoise

Built on `nnnoiseless` (zero C dependencies): HPF → RNNoise + VAD → Noise Gate → AGC/Compressor/Limiter → RFC 6464 meter.

```rust
use alvio_audio::{AudioPipeline, RNNOISE_FRAME_SIZE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = AudioPipeline::studio_voice();
    let input = [0.0f32; RNNOISE_FRAME_SIZE];
    let mut output = [0.0f32; RNNOISE_FRAME_SIZE];
    let metrics = pipeline.process_f32_frame(&input, &mut output)?;
    println!("dBFS={} speaking={}", metrics.rms_dbfs, metrics.is_speaking);
    Ok(())
}
```

## 4. `alvio-protocol` (`0.4.0`) — Signaling JSON v1 Contract

Exports `CURRENT_PROTOCOL_VERSION`, `SignalEnvelope`, `SignalMessage`, `PeerRole`, `PeerInfo`, `TrackInfo`, `BreakoutRoomInfo`, `WhiteboardOp`, `PollInfo`, `PollOptionInfo`, `PinnedMessageInfo`.

```rust
use alvio_core::RoomId;
use alvio_protocol::{SignalEnvelope, SignalMessage};

let env = SignalEnvelope::new(SignalMessage::Join {
    room_id: RoomId::from("room-1"),
    peer_name: "Alice".to_string(),
    metadata: None,
});
let json = env.to_json()?;
let roundtrip = SignalEnvelope::from_json(&json)?;
assert_eq!(roundtrip.body, env.body);
```

## 5. `alvio-webrtc` (`0.4.0`) — Sans-I/O `str0m` Transport & RTP Parser

Exports `AlvioTransport`, `AlvioTransportOutput`, `AlvioRtpPacket`, `RtpHeader`, `AlvioDataPacket`, `ChannelId`, `Reliability`, `KeyframeRequestKind`.

```rust
use alvio_webrtc::AlvioRtpPacket;

if let Ok(pkt) = AlvioRtpPacket::parse(&raw_udp_bytes) {
    println!("ssrc={} seq={}", pkt.header.ssrc, pkt.header.sequence_number);
}
```

## 6. `alvio-sfu` (`0.4.0`) — Zero-Alloc SFU Media Engine

Exports `RtpRouter`, `StreamSource`, `StreamConsumer`, `NackBuffer`, `NackGenerator`, `KeyframeController`, `BweController`, `DynacastController`, `ActiveSpeakerDetector`, `DataRouter`, `RtpQualityTracker`, `SvcLayerFilter`, `RoomPipe`.

```rust
use alvio_sfu::{SvcLayerFilter, SvcLayerTarget, SvcPacketDescriptor};

let mut filter = SvcLayerFilter::new(SvcLayerTarget { spatial: 0, temporal: 2 });
let forward = filter.should_forward(SvcPacketDescriptor {
    spatial: 0,
    temporal: 1,
    is_keyframe: false,
    is_end_of_frame: true,
});
assert!(forward);
```

## 7. `alvio-signal` (`0.4.0`) — Axum 0.8 WebSocket Signaling & Room Registry

Exports `RoomRegistry`, `RoomSession`, `PeerSession`, `PEER_CHANNEL_CAPACITY`, `AuthVerifier`, `AlvioJwtClaims`, `MediaBridge`, `create_signaling_router`, `create_signaling_router_with_bridge`, `create_signaling_router_with_config`, `create_signaling_routes_without_health`.

```rust
use alvio_signal::{create_signaling_router, RoomRegistry};

let registry = RoomRegistry::new(100);
let _router = create_signaling_router(registry, "node-1".to_string());
```

## 8. `alvio-storage` (`0.4.0`) — Pluggable Recording Storage

Exports `StorageBackend` trait, `StorageMetadata`, `StorageError`, and path-traversal-hardened `LocalStorage` (plus S3-compatible interface).

```rust
use alvio_storage::{LocalStorage, StorageBackend};
use bytes::Bytes;

let storage = LocalStorage::new("./recordings");
storage.put("room-a/clip.webm", Bytes::from_static(b"data")).await?;
assert!(storage.exists("room-a/clip.webm").await?);
```

## 9. `alvio-egress` (`0.4.0`) — Hybrid WebM + Isolated FFmpeg Recording & RTMP

Exports `RecordingManager`, `LiveEgressWorker`, `EgressWorkerOptions`, `EgressEngine`, `EgressLayout`, `OutputFormat` (`WebM`, `Mp4`, `Hls`, `Rtmp`), `NativeWebmMuxer`, `Vp8Depacketizer`, `FfmpegSupervisor`, `MediaTap`, and grid/speaker filter builders.

```rust
use alvio_egress::{compute_grid_geometry, EgressLayout};

let grid = compute_grid_geometry(4, 1280, 720);
assert_eq!(grid.tiles.len(), 4);
let _layout = EgressLayout::Grid;
```

## 10. `alvio-ingress` (`0.4.0`) — IETF WHIP Ingest & WHEP Playback

Exports `WhipState`, `WhipRegistry`, `create_whip_router` (`/whip/*`), `WhepState`, and `create_whep_router` (`/whep/*`).

```rust
use alvio_ingress::{create_whep_router, create_whip_router, WhepState, WhipRegistry, WhipState};
use alvio_signal::RoomRegistry;
use std::net::SocketAddr;

let rooms = RoomRegistry::new(100);
let addr: SocketAddr = "0.0.0.0:7882".parse()?;
let _whip = create_whip_router(WhipState::new(WhipRegistry::new(), rooms.clone(), addr, None));
let _whep = create_whep_router(WhepState::new(WhipRegistry::new(), rooms, addr, None));
```

## 11. `alvio-hooks` (`0.4.0`) — Async HMAC-SHA256 Webhooks

Exports `WebhookDispatcher`, `WebhookSigner`, `WebhookEvent`, `WebhookEventType`, `WebhookError`.

```rust
use alvio_hooks::WebhookSigner;

let signer = WebhookSigner::new("secret-key")?;
let payload = br#"{"event":"room_created"}"#;
let sig = signer.sign(1_700_000_000, payload)?;
assert!(sig.starts_with("sha256="));
```

## 12. `alvio-observe` (`0.4.0`) — Prometheus Metrics & Health Probes

Exports `init_telemetry`, `get_metrics`, `AlvioMetrics`, `metrics_handler`, `health_handler`, `ready_handler`, `set_draining`, `is_draining`.

```rust
use alvio_observe::{get_metrics, init_telemetry};

init_telemetry("info")?;
get_metrics().record_packet_in(1200);
let prom_text = get_metrics().render_prometheus();
assert!(prom_text.contains("alvio_packets_in_total"));
```

## 13. `alvio-cluster` (`0.4.0`) — Multi-Node Placement & Draining

Exports `ClusterRegistry`, `ClusterNode`, `NodeStatus`, `DrainController`, `PlacementStrategy`, `ConsistentHashPlacement` (deterministic FNV-1a), and `LeastLoadedPlacement`.

```rust
use alvio_cluster::{ClusterNode, ClusterRegistry, ConsistentHashPlacement, PlacementStrategy};

let registry = ClusterRegistry::new();
registry.register(ClusterNode::new("sg-1", "10.0.0.1:7880", "10.0.0.1:7882"));
let placement = ConsistentHashPlacement::new();
let _chosen = placement.select_node("room-global", &registry.healthy_nodes());
```

## 14. `alvio-client-core` (`0.4.0`) — Cross-Platform Native Engine & C-ABI FFI

Exports `ClientRoom`, `ClientEvent`, `ConnectionState`, `SignalingTransport`, and C-ABI functions:
- `alvio_client_create(version)`
- `alvio_client_destroy(handle)`
- `alvio_client_state(handle)`
- `alvio_client_join(handle, room_id, peer_name)`
- `alvio_client_publish_track(handle, kind, source)` (`0` = audio, `1` = video)
- `alvio_client_send_data(handle, payload, reliable)`
- `alvio_client_leave(handle)`
- `alvio_client_poll_event(handle)`
- `alvio_client_free_string(ptr)`
