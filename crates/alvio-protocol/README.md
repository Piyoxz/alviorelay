# alvio-protocol

> **Versioned JSON v1 WebSocket signaling envelope and message types for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-protocol.svg)](https://crates.io/crates/alvio-protocol)
[![docs.rs](https://docs.rs/alvio-protocol/badge.svg)](https://docs.rs/alvio-protocol)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Shared signaling contract used by `alvio-signal`, `alvio-client-core`, and `alvio-relay`. For the runnable server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. Full spec: **[API Reference](https://github.com/Piyoxz/alviorelay/blob/main/docs/API_REFERENCE.md)** • **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)**.

## Envelope Schema (`SignalEnvelope`, v1)

```json
{
  "version": 1,
  "id": "msg_0193abcdef",
  "type": "join",
  "payload": {
    "room_id": "standup-room",
    "peer_name": "Alice"
  }
}
```

Unit variants (`whiteboard_sync_request`, `close_breakout_rooms`, `polls_sync_request`, `unpin_message`, `leave`, `ping`, `pong`) omit `payload`.

## Installation

```toml
[dependencies]
alvio-protocol = "0.4.0"
```

## Quick Example

```rust
use alvio_core::RoomId;
use alvio_protocol::{SignalEnvelope, SignalMessage};

let env = SignalEnvelope::new(SignalMessage::Join {
    room_id: RoomId::from("room-1"),
    peer_name: "Alice".to_string(),
    metadata: None,
});
let json = env.to_json()?;
let parsed = SignalEnvelope::from_json(&json)?;
assert_eq!(parsed.body, env.body);
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
