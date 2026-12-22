# Panduan Lengkap AlvioRelay (Bahasa Indonesia)

Bingung mulai dari mana, terutama kalau baru menemukan `alvio-core` di crates.io? Panduan ini menjelaskan semuanya dari nol dengan bahasa yang sederhana sampai siap deploy production.

---

## 1. Bedanya `alvio-core`, `alvio-relay`, dan Crate Lainnya

Banyak orang mengira `alvio-core` adalah server meeting yang langsung dijalankan. **Bukan.** Berikut bedanya:

- **`alvio-relay`** → **Server utama yang langsung dijalankan** (CLI, WebSocket signaling, WebRTC SFU, REST API, WHIP/WHEP, Egress, Prometheus).
- **`alvio-core`** → **Fondasi tipe data & konfigurasi** (`RoomId`, `PeerId`, `TrackId`, `AlvioConfig`, `AlvioError`). Tidak ada server di dalamnya; dipakai oleh semua crate lain.
- **`alvio-sfu` + `alvio-webrtc`** → Mesin SFU & transport WebRTC (`str0m`) kalau kamu ingin bikin server custom sendiri di Rust.
- **`alvio-audio`** → Mesin pembersih suara **RNNoise pure-Rust** (tanpa dependensi C) untuk menghilangkan noise mic.
- **`@alviorelay/client`** (`clients/web`) → SDK TypeScript/JavaScript untuk browser (React, Next.js, Vue, Vanilla JS).

Daftar lengkap 14 crate ada di **[CRATES_GUIDE.md](CRATES_GUIDE.md)**.

---

## 2. Jalankan Server dalam 60 Detik

Pastikan **Rust 1.80+** sudah terpasang. **FFmpeg itu opsional**: rekaman WebM pure-Rust (`native_webm`) jalan tanpa FFmpeg. FFmpeg hanya diperlukan untuk MP4, HLS, RTMP Live Push, dan layout Grid/Speaker.

```bash
git clone https://github.com/Piyoxz/alviorelay.git
cd alviorelay

# Cek port, CPU, FFmpeg, dan URL endpoint
cargo run -p alvio-relay -- doctor

# Validasi file konfigurasi alvio-relay.toml
cargo run -p alvio-relay -- check

# Jalankan server
cargo run -p alvio-relay -- start
```

Cek apakah server sudah hidup:

```bash
curl http://localhost:7880/health
curl http://localhost:7880/ready
```

Atau pakai Docker Compose (sekalian Prometheus + Grafana):

```bash
docker compose up -d
```

Port default:
- HTTP / WebSocket / REST API / WHIP / WHEP: **`7880`**
- WebRTC Media UDP: **`7882`**

---

## 3. Coba Demo Meeting di Browser

Buka terminal baru:

```bash
python -m http.server 3000 --directory clients/web/demo
```

Lalu buka **`http://localhost:3000`**.

- Kalau `alvio-relay` sedang jalan, demo langsung terhubung ke `ws://localhost:7880/ws`.
- Kalau server belum jalan, demo otomatis masuk **Mode Demo Interaktif** supaya kamu tetap bisa mencoba semua tombol UI:
  - Mic, Kamera, Screen Share, Simulcast switcher (High/Med/Low)
  - Background Blur / Virtual Background / AR HUD & Low-Light Boost
  - RNNoise Audio Studio (VU meter & VAD)
  - Live Subtitles (CC) + export transkrip `.SRT` & `.TXT`
  - Reaksi Emoji & Angkat Tangan
  - Perekaman Hybrid Egress (`WebM` pure-Rust, `MP4`, `HLS`, dan **RTMP Live Push** ke YouTube/Twitch)
  - **Live Polls** (buat polling, vote real-time, tutup polling)
  - **Pinned Announcements** (ketik `/pin pesan penting` di chat)
  - **Spotlight Peserta** (klik tombol `Pin` pada tile peserta)
  - Host Moderation (Lock Room, Waiting Lobby, Approve/Reject, Kick, Mute)
  - Breakout Rooms + pengumuman ke semua breakout
  - Chat E2EE zero-knowledge (AES-256-GCM)
  - Papan Tulis Kolaboratif + export PNG

---

## 4. Pakai Web SDK di Aplikasi Frontend Kamu

Build SDK lokal dulu di folder `clients/web`:

```bash
cd clients/web
npm install
npm run build
npm test
```

Contoh kode TypeScript minimal:

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom({
  iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  opusFec: true,
  opusDtx: true,
});

room.on('connected', ({ peerId }) => {
  console.log('Terhubung sebagai:', peerId);
  void room.join('rapat-tim', 'Budi');
});

room.on('trackSubscribed', ({ track }) => {
  const el = document.createElement(track.kind === 'video' ? 'video' : 'audio');
  el.srcObject = new MediaStream([track]);
  el.autoplay = true;
  if (el instanceof HTMLVideoElement) el.playsInline = true;
  document.body.appendChild(el);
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

Contoh fitur meeting tambahan di SDK:

```typescript
await room.sendData('Halo semuanya!', { reliable: true });
room.sendCaption('Selamat pagi tim', { language: 'id-ID', isFinal: true });
await room.enableE2ee('passphrase-rahasia');
await room.sendEncryptedChat('Pesan rahasia');
room.createPoll('Lanjut rilis hari ini?', ['Gas', 'Besok']);
room.setSpotlight('peer-id-pembicara');
room.pinMessage('Link materi ada di deskripsi.');
room.createBreakoutRooms(['Tim Backend', 'Tim Frontend']);
```

---

## 5. Keamanan & Token JWT

Untuk development awal, `auth.provider = "no_auth"` langsung bisa dipakai.
Untuk production, ubah `alvio-relay.toml`:

```toml
[auth]
provider = "jwt"
secret_key = "ganti-dengan-secret-panjang-dan-acak"
```

Buat token host lewat CLI:

```bash
cargo run -p alvio-relay -- token --room rapat-tim --sub user-1 --name Budi --role host
```

Atau lewat REST API (`POST /api/tokens`):

```bash
curl -X POST http://localhost:7880/api/tokens \
  -H "Authorization: Bearer $HOST_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"room":"rapat-tim","sub":"user-2","name":"Siti","role":"participant"}'
```

Catatan penting:
- Saat `auth.provider` adalah `"jwt"` atau `"api_key"`, endpoint admin (`/metrics`, `/api/sfu/stats`, `/api/rooms/*`, `/api/tokens`, `/api/egress/*`) wajib menyertakan header `Authorization: Bearer <token>`.
- Peran `viewer` hanya boleh menonton/mendengar, tidak bisa publish media, chat, atau menggambar whiteboard.

---

## 6. Rekam Meeting & Live Push ke YouTube/Twitch

Aktifkan di `alvio-relay.toml`:

```toml
[egress]
enabled = true
storage_backend = "local"
local_storage_dir = "./recordings"
```

- **Rekam WebM ringan (Pure Rust, tanpa FFmpeg)**:
  `POST /api/egress/start` dengan `{"room_id":"rapat-tim","format":"webm","engine":"native_webm","layout":"single"}`
- **Rekam MP4 Grid 2x2 (FFmpeg terisolasi)**:
  `{"room_id":"rapat-tim","format":"mp4","layout":"grid","grid_slots":4}`
- **Live Push RTMP (YouTube/Twitch/Facebook)**:
  `{"room_id":"rapat-tim","format":"rtmp","layout":"speaker","rtmp_url":"rtmp://a.rtmp.youtube.com/live2/KEY_KAMU"}`
- **Stop rekaman**:
  `POST /api/egress/stop` dengan `{"session_id":"SESSION_ID"}`

Kalau FFmpeg crash atau kehabisan CPU, server meeting utama **tetap hidup normal** karena FFmpeg berjalan di proses OS terpisah.

---

## 7. Streaming dari OBS (WHIP) & Nonton Cepat (WHEP)

Aktifkan di `alvio-relay.toml`:

```toml
[ingress]
enabled = true
whip_port = 7885
# bearer_token = "token-rahasia-obs"
```

- **OBS Studio WHIP URL**: `http://localhost:7880/whip/rapat-tim`
- **Player WHEP URL**: `POST http://localhost:7880/whep/rapat-tim` (`Content-Type: application/sdp`)

---

## 8. Troubleshooting Singkat

- **Audio/video tidak tersambung di VPS/cloud?** Set `rtc.use_external_ip = true` dan `rtc.external_ip = "IP_PUBLIK_VPS"` di `alvio-relay.toml`, lalu buka port UDP `7882` di firewall.
- **Port sudah dipakai aplikasi lain?** Jalankan `cargo run -p alvio-relay -- doctor` untuk mengecek port `7880` dan `7882`.
- **Error `401 Unauthorized` di `/api/rooms` atau `/api/egress`?** Pastikan kamu mengirim `Authorization: Bearer <token>` dengan role `host` atau `moderator` (untuk mode `jwt`).
- **Detail masalah lainnya**: baca **[troubleshooting.md](troubleshooting.md)** dan **[API_REFERENCE.md](API_REFERENCE.md)**.
