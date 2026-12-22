# Web Client SDK Guide — `@alviorelay/client` (`0.4.0`)

Official TypeScript & JavaScript SDK for modern browsers (Chrome, Edge, Firefox, Safari).

---

## 1. Build & Install (Local Workspace)

```bash
cd clients/web
npm install
npm run build
npm test
```

*(Once published to npm, install with `npm install @alviorelay/client`.)*

---

## 2. Connect, Join & Subscribe

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom({
  iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  opusFec: true,
  opusDtx: true,
  statsIntervalMs: 2000,
});

room.on('connected', ({ peerId, nodeId }) => {
  console.log(`Connected to ${nodeId} as ${peerId}`);
  void room.join('ruang-rapat-utama', 'Budi Pratama');
});

room.on('roomJoined', ({ roomId, peers, tracks }) => {
  console.log('Joined', roomId, { peers, tracks });
  for (const track of tracks) {
    void room.subscribe(track.id, { preferredLayer: 'high' });
  }
});

room.on('trackPublished', (track) => {
  void room.subscribe(track.id, { preferredLayer: 'high' });
});

room.on('trackSubscribed', ({ track }) => {
  const el = document.createElement(track.kind === 'video' ? 'video' : 'audio');
  el.srcObject = new MediaStream([track]);
  el.autoplay = true;
  if (el instanceof HTMLVideoElement) el.playsInline = true;
  document.body.appendChild(el);
});

await room.connect('ws://localhost:7880/ws', optionalJwtToken);
```

---

## 3. Publish Camera, Mic, Screen Share & Simulcast

```typescript
const stream = await navigator.mediaDevices.getUserMedia({
  audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  video: { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 30 } },
});

await room.publishTrack(stream.getAudioTracks()[0], { source: 'microphone' });
await room.publishTrack(stream.getVideoTracks()[0], {
  source: 'camera',
  simulcast: true,
  layers: ['low', 'medium', 'high'],
});

// Swap tracks without renegotiation (great for AR FX or RNNoise toggle)
await room.replaceLocalTrack('camera', processedVideoTrack);

// Dynamic simulcast layer selection
await room.setPreferredLayer('trk_video_123', 'low');
await room.setPreferredLayer('trk_video_123', 'high');

// Stop publishing
await room.unpublishTrack('camera');
```

---

## 4. Full Meeting Suite APIs

```typescript
// Data messaging
await room.sendData(JSON.stringify({ text: 'Halo tim!' }), { reliable: true });

// Live Subtitles / Closed Captions
room.sendCaption('Selamat pagi semuanya', { language: 'id-ID', isFinal: true });
room.on('captionReceived', (cap) => console.log(cap.peer_name, cap.text));

// Live Polls
room.createPoll('Deploy hari ini?', ['Gas', 'Besok']);
room.votePoll('poll_id', 0);
room.closePoll('poll_id');
room.requestPollsSync();

// Spotlight & Pinned Announcement
room.setSpotlight('peer-id-pembicara');
room.pinMessage('Link slide: https://example.com');
room.unpinMessage();

// Host Moderation, Lobby & Lobby Chat
room.setRoomLock(true);
room.setLobbyEnabled(true);
room.sendLobbyMessage('Tunggu 2 menit ya, sedang mulai!', 'waiting-peer-id');
room.approveWaitingPeer('waiting-peer-id');
room.rejectWaitingPeer('waiting-peer-id', 'Full');
room.mutePeer('peer-id', 'audio');
room.kickPeer('peer-id', 'reason');
room.updatePeerRole('peer-id', 'moderator');

// Breakout Rooms
room.createBreakoutRooms(['Tim Backend', 'Tim Frontend']);
room.assignBreakoutPeer('peer-id', 'ruang-utama__bo_1');
room.broadcastToBreakouts('5 menit lagi kembali ke ruang utama.');
room.closeBreakoutRooms();

// Zero-Knowledge E2EE Chat + SFrame Media Frames
const keyId = await room.enableE2ee('room-secret-passphrase');
await room.sendEncryptedChat('Pesan rahasia');

// Collaborative Whiteboard
room.requestWhiteboardSync();
room.sendWhiteboardOp({ id: 'op_1', kind: 'stroke', payload: { color: '#00e5ff', points: [[0, 0], [40, 40]] } });
```

---

## 5. Hybrid Egress Recording & RTMP Live Push

```typescript
// Pure-Rust WebM (zero FFmpeg)
const rec = await room.startRecording('http://localhost:7880', {
  format: 'webm',
  engine: 'native_webm',
  layout: 'single',
  authToken: optionalAdminToken,
});

// Multi-peer Grid MP4 via isolated FFmpeg
await room.startRecording('http://localhost:7880', {
  format: 'mp4',
  layout: 'grid',
  gridSlots: 4,
  width: 1280,
  height: 720,
  authToken: optionalAdminToken,
});

// RTMP Live Push to YouTube / Twitch
await room.startRecording('http://localhost:7880', {
  format: 'rtmp',
  layout: 'speaker',
  rtmpUrl: 'rtmp://a.rtmp.youtube.com/live2/YOUR_KEY',
  authToken: optionalAdminToken,
});

await room.stopRecording('http://localhost:7880', rec.session_id, optionalAdminToken);
```

---

## 6. Clean Teardown

```typescript
await room.leave();
room.disconnect();
```

Both methods close the `RTCPeerConnection`, clear queued ICE candidates, and call `e2ee.clear()` so media frame transforms pass through safely without leaking keys across rooms.
