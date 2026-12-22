# AlvioRelay Signaling Protocol Specification (v1)

Authoritative specification for the WebSocket JSON v1 signaling protocol implemented by `alvio-protocol` and `alvio-signal`. For a compact summary alongside REST/WHIP/WHEP endpoints, see **[API_REFERENCE.md](API_REFERENCE.md)**.

---

## 1. Transport

- **Endpoint**: `GET /ws` (`ws://` local, `wss://` production)
- **Authentication**: Passed inside the initial `connect` message's `token` field (JWT HS256 or API key depending on `auth.provider`).

---

## 2. Universal Message Envelope

Defined by `SignalEnvelope` (`#[serde(flatten)]` over tagged `SignalMessage`):

```json
{
  "version": 1,
  "id": "msg_0193abcdef123456",
  "type": "join",
  "payload": {
    "room_id": "conference-alpha",
    "peer_name": "Alice Developer",
    "metadata": "{\"team\":\"core\"}"
  }
}
```

- `version` *(u8, required)*: `1` (`CURRENT_PROTOCOL_VERSION`).
- `id` *(string, required)*: Unique message ID (e.g. `msg_...`).
- `type` *(string, required)*: `snake_case` variant name.
- `payload` *(object, omitted for unit variants)*: Type-specific fields.

> **Unit variants MUST omit `payload`** (do NOT send `"payload": {}`):
> `whiteboard_sync_request`, `close_breakout_rooms`, `polls_sync_request`, `unpin_message`, `leave`, `ping`, `pong`.

---

## 3. Roles (`PeerRole`)

| Role | Can Publish / Chat / Whiteboard | Can Moderate (Kick/Mute/Lock/Lobby/Breakout/Poll Close/Spotlight/Pin) |
| :--- | :--- | :--- |
| `host` | Yes | Yes (plus `update_peer_role`) |
| `moderator` | Yes | Yes |
| `participant` *(default)* | Yes | No |
| `viewer` | No | No |

---

## 4. Client → Server Examples

### `connect`
```json
{
  "version": 1,
  "id": "msg_1",
  "type": "connect",
  "payload": {
    "token": "eyJ...",
    "client_version": "web-0.4.0"
  }
}
```

### `join`
```json
{
  "version": 1,
  "id": "msg_2",
  "type": "join",
  "payload": {
    "room_id": "conference-alpha",
    "peer_name": "Alice",
    "metadata": null
  }
}
```

### `publish_track` / `unpublish_track`
```json
{
  "version": 1,
  "id": "msg_3",
  "type": "publish_track",
  "payload": {
    "kind": "video",
    "source": "camera",
    "layers": ["low", "medium", "high"]
  }
}
```
Supported `kind` values: `"audio"`, `"video"`, `"screen"`, `"screen_audio"`.
Supported `layers`: `"low"` (RID `"q"`), `"medium"` (RID `"h"`), `"high"` (RID `"f"`).

### `subscribe` / `layer_select`
```json
{
  "version": 1,
  "id": "msg_4",
  "type": "subscribe",
  "payload": {
    "track_id": "trk_123",
    "preferred_layer": "high"
  }
}
```

### Meeting Suite Messages

- **Polls**: `create_poll { question, options }`, `vote_poll { poll_id, option_index }`, `close_poll { poll_id }`, `polls_sync_request` (no `payload`).
- **Spotlight**: `set_spotlight { peer_id }` (`string` or `null`).
- **Pinned Announcements**: `pin_message { text }`, `unpin_message` (no `payload`).
- **Lobby Chat**: `send_lobby_message { target_peer_id?, text }`.
- **Moderation**: `kick_peer { target_peer_id, reason? }`, `mute_peer { target_peer_id, kind }`, `set_room_lock { locked }`, `set_lobby_enabled { enabled }`, `approve_waiting_peer { target_peer_id }`, `reject_waiting_peer { target_peer_id, reason? }`, `update_peer_role { target_peer_id, role }`.
- **Breakout Rooms**: `create_breakout_rooms { names }`, `assign_breakout_peer { target_peer_id, breakout_room_id }`, `broadcast_to_breakouts { message }`, `close_breakout_rooms` (no `payload`).
- **E2EE**: `encrypted_message { destination_peer_ids, key_id, iv_b64, ciphertext_b64, sender_pub_key_b64? }`, `e2ee_key_announce { key_id, public_key_b64 }`.
- **Whiteboard**: `whiteboard_update { op_id, kind, payload }`, `whiteboard_sync_request` (no `payload`).
- **Captions & Data**: `caption { text, language, is_final }`, `data_message { destination_peer_ids, payload, reliable }`.

---

## 5. Server → Client Key Messages

- `ack { peer_id, node_id }`
- `room_joined { room_id, self_peer_id, peers, active_tracks }`
- `peer_joined { peer }`, `peer_left { peer_id, reason }`
- `remote_offer { sdp }`, `remote_answer { sdp }`, `remote_candidate { candidate, sdp_mid?, sdp_mline_index? }`
- `track_published { track }`, `track_unpublished { track_id }`
- `data_received { source_peer_id, payload }`
- `active_speakers_changed { speakers }`
- `caption_received { peer_id, peer_name, text, language, is_final, timestamp_ms }`
- `poll_created { poll }`, `poll_updated { poll }`, `poll_closed { poll_id }`, `polls_snapshot { polls }`
- `spotlight_updated { peer_id, by_peer_id }`
- `pinned_message_updated { message }`
- `lobby_message_received { from_peer_name, text, timestamp_ms }`
- `waiting_in_lobby { room_id, message }`, `lobby_peer_waiting { peer }`, `lobby_rejected { room_id, reason }`
- `breakout_rooms_updated { parent_room_id, rooms }`, `move_to_room { target_room_id, room_name, reason }`, `breakout_announcement { from_peer_name, message }`
- `encrypted_message_received { source_peer_id, source_peer_name, key_id, iv_b64, ciphertext_b64, sender_pub_key_b64?, timestamp_ms }`
- `e2ee_key_announced { peer_id, key_id, public_key_b64 }`
- `whiteboard_event { op }`, `whiteboard_snapshot { ops }`
- `peer_kicked { reason }`, `mute_requested { by_peer_id, kind }`, `room_state_updated { locked, lobby_enabled }`, `peer_role_updated { peer_id, role }`
- `error { code, message }`
- `pong` *(no `payload`)*

---

## 6. Heartbeat

- Clients send `{ "version": 1, "id": "hb_1", "type": "ping" }` every **15 seconds**.
- The server responds with `{ "version": 1, "id": "...", "type": "pong" }`.
- WebSocket protocol-level Ping frames are handled automatically by the transport without emitting unsolicited JSON `pong` envelopes.
