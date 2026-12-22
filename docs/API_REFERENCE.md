# AlvioRelay API Reference

Complete reference for HTTP/REST endpoints, WHIP/WHEP media endpoints, CLI commands, and WebSocket signaling protocol v1.

---

## 1. CLI Commands (`alvio-relay`)

| Command | Description |
| :--- | :--- |
| `alvio-relay start [--port <PORT>] [--config <PATH>]` | Start the HTTP/WS + WebRTC UDP server |
| `alvio-relay check [--config <PATH>]` | Validate config file and env overrides |
| `alvio-relay doctor [--config <PATH>]` | Check CPU cores, ports, FFmpeg/ffprobe, and print quickstart URLs |
| `alvio-relay config [--config <PATH>]` | Print resolved configuration JSON (secrets redacted) |
| `alvio-relay token --room <ID> --sub <UID> [--name <NAME>] [--role <ROLE>] [--ttl-secs <SECS>] [--secret <KEY>]` | Mint an HS256 JWT token |
| `alvio-relay version` | Print version, OS/arch, and license |

---

## 2. Authentication

When `auth.provider = "no_auth"`, all endpoints accept unauthenticated requests.
When `auth.provider = "jwt"` or `"api_key"`, send:
- Header: `Authorization: Bearer <token>` (or query param `?token=<token>`).
- For `jwt`, admin REST endpoints (`/metrics`, `/api/sfu/stats`, `/api/rooms/*`, `/api/tokens`, `/api/egress/*`) require `role` of `host` or `moderator` (`403 Forbidden` otherwise).

---

## 3. REST & Observability Endpoints

### Probes & Telemetry

| Method | Path | Auth | Description |
| :--- | :--- | :--- | :--- |
| `GET` | `/health` | Public | Liveness probe |
| `GET` | `/ready` | Public | Readiness probe (`503` while draining) |
| `GET` | `/metrics` | Admin (when auth enabled) | Prometheus OpenMetrics text format |
| `GET` | `/api/sfu/stats` | Admin (when auth enabled) | Live SFU engine JSON stats |

### Rooms & Tokens Management (`/api/*`)

| Method | Path | Body / Response |
| :--- | :--- | :--- |
| `GET` | `/api/rooms` | `{ "rooms": [{ "room_id", "peer_count", "waiting_count", "locked", "lobby_enabled", "breakout_count", "recording" }] }` |
| `GET` | `/api/rooms/{room_id}/peers` | `{ "peers": [PeerInfo] }` |
| `POST` | `/api/rooms/{room_id}/kick` | Body: `{ "peer_id": "...", "reason": "..." }` |
| `POST` | `/api/rooms/{room_id}/mute` | Body: `{ "peer_id": "...", "kind": "audio" \| "video" }` |
| `POST` | `/api/rooms/{room_id}/lock` | Body: `{ "locked"?: bool, "lobby_enabled"?: bool }` |
| `POST` | `/api/tokens` | Body: `{ "room", "sub", "name"?, "role"?, "ttl_secs"?: 3600 }` → `201 { "token", "expires_at" }` |

### Hybrid Egress Recording & RTMP Push (`/api/egress/*`)

| Method | Path | Body / Notes |
| :--- | :--- | :--- |
| `GET` | `/api/egress` | `{ "enabled": bool, "active_recordings": number }` |
| `POST` | `/api/egress/start` | `{ "room_id", "format"?: "webm"\|"mp4"\|"hls"\|"rtmp", "engine"?: "auto"\|"native_webm"\|"ffmpeg", "layout"?: "single"\|"grid"\|"speaker", "grid_slots"?: 1..9, "width"?, "height"?, "destination_path"?, "rtmp_url"?, "record_audio"?: true, "record_video"?: true }` |
| `POST` | `/api/egress/stop` | `{ "session_id": "..." }` |
| `GET` | `/api/egress/{session_id}` | Session status & captured packet/byte metrics |

---

## 4. WHIP Ingest & WHEP Playback (when `ingress.enabled = true`)

Bearer authentication uses `ingress.bearer_token` (or falls back to `auth.secret_key` when `auth.provider = "api_key"`).

| Protocol | Method | Path | Content-Type / Behavior |
| :--- | :--- | :--- | :--- |
| **WHIP** | `POST` | `/whip/{room_id}` | `application/sdp` → `201 Created` SDP answer + `Location: /whip/resource/{id}` + `ETag` |
| **WHIP** | `PATCH` | `/whip/resource/{resource_id}` | `application/trickle-ice-sdpfrag` → `204 No Content` |
| **WHIP** | `DELETE` | `/whip/resource/{resource_id}` | Teardown WHIP publisher session |
| **WHIP** | `OPTIONS` | `/whip/{room_id}` or `/whip/resource/{id}` | CORS & Accept-Post/Patch headers |
| **WHEP** | `POST` | `/whep/{room_id}` | `application/sdp` → `201 Created` SDP answer for Viewer playback + `Location: /whep/resource/{id}` |
| **WHEP** | `PATCH` | `/whep/resource/{resource_id}` | `application/trickle-ice-sdpfrag` → `204 No Content` |
| **WHEP** | `DELETE` | `/whep/resource/{resource_id}` | Teardown WHEP viewer session |
| **WHEP** | `OPTIONS` | `/whep/{room_id}` or `/whep/resource/{id}` | CORS & Accept-Post/Patch headers |

---

## 5. WebSocket Signaling Protocol v1 (`GET /ws`)

### Universal Envelope

```json
{
  "version": 1,
  "id": "msg_abc123",
  "type": "join",
  "payload": {
    "room_id": "standup-room",
    "peer_name": "Alice"
  }
}
```

> **Important:** Unit variants (`whiteboard_sync_request`, `close_breakout_rooms`, `polls_sync_request`, `unpin_message`, `leave`, `ping`, `pong`) **must omit `payload`** (do NOT send `"payload": {}`).

### Client → Server Messages

| `type` | `payload` fields |
| :--- | :--- |
| `connect` | `token?`, `client_version` |
| `join` | `room_id`, `peer_name`, `metadata?` |
| `offer` / `answer` | `sdp` |
| `candidate` | `candidate`, `sdp_mid?`, `sdp_mline_index?` |
| `publish_track` | `kind`, `source`, `layers` |
| `unpublish_track` | `track_id` |
| `subscribe` | `track_id`, `preferred_layer?` |
| `layer_select` | `track_id`, `layer` |
| `data_message` | `destination_peer_ids`, `payload`, `reliable` |
| `caption` | `text`, `language`, `is_final` |
| `kick_peer` | `target_peer_id`, `reason?` |
| `mute_peer` | `target_peer_id`, `kind` |
| `set_room_lock` | `locked` |
| `set_lobby_enabled` | `enabled` |
| `approve_waiting_peer` | `target_peer_id` |
| `reject_waiting_peer` | `target_peer_id`, `reason?` |
| `update_peer_role` | `target_peer_id`, `role` |
| `create_breakout_rooms` | `names` |
| `assign_breakout_peer` | `target_peer_id`, `breakout_room_id` |
| `broadcast_to_breakouts` | `message` |
| `close_breakout_rooms` | *(omit `payload`)* |
| `encrypted_message` | `destination_peer_ids`, `key_id`, `iv_b64`, `ciphertext_b64`, `sender_pub_key_b64?` |
| `e2ee_key_announce` | `key_id`, `public_key_b64` |
| `whiteboard_update` | `op_id`, `kind`, `payload` |
| `whiteboard_sync_request` | *(omit `payload`)* |
| `create_poll` | `question`, `options` |
| `vote_poll` | `poll_id`, `option_index` |
| `close_poll` | `poll_id` |
| `polls_sync_request` | *(omit `payload`)* |
| `set_spotlight` | `peer_id` (`string \| null`) |
| `pin_message` | `text` |
| `unpin_message` | *(omit `payload`)* |
| `send_lobby_message` | `target_peer_id?`, `text` |
| `leave` | *(omit `payload`)* |
| `ping` | *(omit `payload`)* |

### Server → Client Messages

| `type` | `payload` fields |
| :--- | :--- |
| `ack` | `peer_id`, `node_id` |
| `room_joined` | `room_id`, `self_peer_id`, `peers`, `active_tracks` |
| `peer_joined` | `peer` |
| `peer_left` | `peer_id`, `reason` |
| `remote_offer` / `remote_answer` | `sdp` |
| `remote_candidate` | `candidate`, `sdp_mid?`, `sdp_mline_index?` |
| `track_published` | `track` |
| `track_unpublished` | `track_id` |
| `data_received` | `source_peer_id`, `payload` |
| `active_speakers_changed` | `speakers` |
| `caption_received` | `peer_id`, `peer_name`, `text`, `language`, `is_final`, `timestamp_ms` |
| `peer_kicked` | `reason` |
| `mute_requested` | `by_peer_id`, `kind` |
| `room_state_updated` | `locked`, `lobby_enabled` |
| `waiting_in_lobby` | `room_id`, `message` |
| `lobby_peer_waiting` | `peer` |
| `lobby_rejected` | `room_id`, `reason` |
| `peer_role_updated` | `peer_id`, `role` |
| `breakout_rooms_updated` | `parent_room_id`, `rooms` |
| `move_to_room` | `target_room_id`, `room_name`, `reason` |
| `breakout_announcement` | `from_peer_name`, `message` |
| `encrypted_message_received` | `source_peer_id`, `source_peer_name`, `key_id`, `iv_b64`, `ciphertext_b64`, `sender_pub_key_b64?`, `timestamp_ms` |
| `e2ee_key_announced` | `peer_id`, `key_id`, `public_key_b64` |
| `whiteboard_event` | `op` |
| `whiteboard_snapshot` | `ops` |
| `poll_created` | `poll` |
| `poll_updated` | `poll` |
| `poll_closed` | `poll_id` |
| `polls_snapshot` | `polls` |
| `spotlight_updated` | `peer_id`, `by_peer_id` |
| `pinned_message_updated` | `message` (`PinnedMessageInfo \| null`) |
| `lobby_message_received` | `from_peer_name`, `text`, `timestamp_ms` |
| `error` | `code`, `message` |
| `pong` | *(no `payload`)* |
