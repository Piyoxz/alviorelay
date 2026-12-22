# Getting Started with AlvioRelay

This guide takes you from zero to a live WebRTC room, JWT-secured REST API, WHIP/WHEP streaming, and egress recording in a few minutes.

> Untuk versi Bahasa Indonesia, buka **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)**.

---

## 1. Understand the Pieces

- **`alvio-relay`** is the runnable SFU server binary.
- **`alvio-core`** is the foundational Rust library (types, `AlvioConfig`, errors) used by `alvio-relay` and the other 12 crates.
- **`@alviorelay/client`** (`clients/web`) is the TypeScript Web SDK.
- **`clients/web/demo`** is a zero-build browser meeting UI that works live or in interactive demo mode.

Need to pick a specific Rust crate? See **[CRATES_GUIDE.md](CRATES_GUIDE.md)**.

---

## 2. Run Diagnostics & Start the Server

Prerequisites: **Rust 1.80+** (or Docker). **FFmpeg is optional** — pure-Rust `native_webm` recording works without it; FFmpeg unlocks MP4, HLS, RTMP live push, and multi-peer grid/speaker layouts.

```bash
git clone https://github.com/Piyoxz/alviorelay.git
cd alviorelay

# 1. Check CPU cores, TCP/UDP port availability, and FFmpeg/ffprobe
cargo run -p alvio-relay -- doctor

# 2. Validate alvio-relay.toml and environment overrides
cargo run -p alvio-relay -- check

# 3. Start the server (HTTP/WS on :7880, WebRTC UDP on :7882)
cargo run -p alvio-relay -- start
```

Check health:

```bash
curl http://localhost:7880/health
curl http://localhost:7880/ready
```

You can also run the server with Docker Compose (includes Prometheus and Grafana):

```bash
docker compose up -d
```

---

## 3. Try the Interactive Web Demo

In a second terminal:

```bash
python -m http.server 3000 --directory clients/web/demo
```

Open `http://localhost:3000` and click **Gabung Ruangan**.
- Keep the signaling URL as `ws://localhost:7880/ws` to talk to your running `alvio-relay`.
- If the server is stopped, the demo automatically enters interactive simulation mode so you can test the UI offline.

---

## 4. Connect Using the TypeScript Web SDK

Build and test the SDK locally:

```bash
cd clients/web
npm install
npm run build
npm test
```

Minimal browser usage:

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom({
  iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  opusFec: true,
  opusDtx: true,
});

room.on('connected', () => {
  void room.join('team-sync', 'Alice');
});

room.on('roomJoined', ({ peers, tracks }) => {
  console.log('Joined!', { peers, tracks });
});

room.on('trackSubscribed', ({ track }) => {
  const media = document.createElement(track.kind === 'video' ? 'video' : 'audio');
  media.srcObject = new MediaStream([track]);
  media.autoplay = true;
  if (media instanceof HTMLVideoElement) media.playsInline = true;
  document.body.appendChild(media);
});

await room.connect('ws://localhost:7880/ws');

const stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: true });
await room.publishTrack(stream.getAudioTracks()[0], { source: 'microphone' });
await room.publishTrack(stream.getVideoTracks()[0], {
  source: 'camera',
  simulcast: true,
  layers: ['low', 'medium', 'high'],
});
```

---

## 5. Enable Authentication & Mint JWT Tokens

Update `alvio-relay.toml`:

```toml
[auth]
provider = "jwt"
secret_key = "replace-with-a-long-random-secret"
```

Mint a host token via CLI:

```bash
cargo run -p alvio-relay -- token \
  --room team-sync \
  --sub user-alice \
  --name Alice \
  --role host \
  --ttl-secs 3600
```

Or mint via REST API using a host/moderator JWT (or API key when `provider = "api_key"`):

```bash
curl -X POST http://localhost:7880/api/tokens \
  -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"room":"team-sync","sub":"user-bob","name":"Bob","role":"participant","ttl_secs":3600}'
```

Pass the token to the Web SDK:

```typescript
await room.connect('ws://localhost:7880/ws', token);
```

When `auth.provider` is `"jwt"` or `"api_key"`, admin endpoints (`/metrics`, `/api/sfu/stats`, `/api/rooms/*`, `/api/tokens`, `/api/egress/*`) require `Authorization: Bearer <token>` (or `?token=...`).

---

## 6. Record Meetings & Push RTMP Live Streams

Enable egress in `alvio-relay.toml`:

```toml
[egress]
enabled = true
storage_backend = "local"
local_storage_dir = "./recordings"
```

### Pure-Rust WebM (Zero FFmpeg)

```bash
curl -X POST http://localhost:7880/api/egress/start \
  -H "Content-Type: application/json" \
  -d '{"room_id":"team-sync","format":"webm","engine":"native_webm","layout":"single"}'
```

### Isolated FFmpeg Grid MP4 or RTMP Live Push

```bash
curl -X POST http://localhost:7880/api/egress/start \
  -H "Content-Type: application/json" \
  -d '{"room_id":"team-sync","format":"mp4","layout":"grid","grid_slots":4}'

curl -X POST http://localhost:7880/api/egress/start \
  -H "Content-Type: application/json" \
  -d '{"room_id":"team-sync","format":"rtmp","layout":"speaker","rtmp_url":"rtmp://a.rtmp.youtube.com/live2/YOUR_KEY"}'
```

Stop any session:

```bash
curl -X POST http://localhost:7880/api/egress/stop \
  -H "Content-Type: application/json" \
  -d '{"session_id":"SESSION_ID_FROM_START"}'
```

---

## 7. Ingest with WHIP & Play Back with WHEP

Enable ingress in `alvio-relay.toml`:

```toml
[ingress]
enabled = true
whip_port = 7885
# bearer_token = "my-stream-token"
```

- **OBS Studio WHIP Server URL**: `http://localhost:7880/whip/team-sync` (optional Bearer token)
- **WHEP Playback URL**: `POST http://localhost:7880/whep/team-sync` with `Content-Type: application/sdp`

See **[whip-guide.md](whip-guide.md)** and **[API_REFERENCE.md](API_REFERENCE.md)** for full details.

---

## 8. Next Steps

- Full REST & WebSocket protocol reference: **[API_REFERENCE.md](API_REFERENCE.md)**
- All 14 Rust crates explained: **[CRATES_GUIDE.md](CRATES_GUIDE.md)**
- Production deployment (TLS, Caddy, Nginx, systemd, UDP tuning): **[deployment.md](deployment.md)**
- Webhook verification: **[webhooks-guide.md](webhooks-guide.md)**
- Common issues & fixes: **[troubleshooting.md](troubleshooting.md)**
