# @alviorelay/client (`0.4.0`)

> **Official TypeScript & JavaScript Web Client SDK for AlvioRelay WebRTC SFU.**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

Lightweight browser SDK with zero heavy runtime dependencies, built for Chrome, Edge, Firefox, and Safari.

Full guide: **[docs/clients/web.md](https://github.com/Piyoxz/alviorelay/blob/main/docs/clients/web.md)** • Bahasa Indonesia: **[docs/PANDUAN_INDONESIA.md](https://github.com/Piyoxz/alviorelay/blob/main/docs/PANDUAN_INDONESIA.md)**.

## Build & Test (Local)

```bash
cd clients/web
npm install
npm run build
npm test
```

## Quick Example

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom({
  iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  opusFec: true,
  opusDtx: true,
});

room.on('connected', ({ peerId, nodeId }) => {
  console.log(`Connected to ${nodeId} as ${peerId}`);
  void room.join('conference-101', 'Alice');
});

room.on('roomJoined', ({ tracks }) => {
  for (const t of tracks) void room.subscribe(t.id, { preferredLayer: 'high' });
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

## Included Modules

- `AlvioRoom` — signaling, WebRTC negotiation (serialized offer queue + ICE buffering + `recvonly` transceivers), simulcast, polls, spotlight, pinned messages, lobby chat, breakouts, moderation, captions, hybrid egress/RTMP recording.
- `AlvioAudioProcessor` — 48 kHz WebAudio DSP + inline noise gate worklet + optional RNNoise WASM hook.
- `AlvioVideoProcessor` — MediaPipe GPU selfie segmentation / virtual backgrounds / bokeh blur / AR studio HUD with offline Canvas2D fallback.
- `AlvioCaptionController` — Web Speech API live captions + external STT hook + `.SRT`/`.TXT` export.
- `AlvioE2eeManager` — zero-knowledge AES-256-GCM chat & SFrame media frame transform with safe passthrough after `clear()`.
- `AlvioWhiteboardController` — pen, highlighter, line, rect, circle, text, laser, eraser, undo, clear, snapshot sync, PNG export.
- `RtcQualityMonitor` — ITU-T G.107 MOS scoring & RTT/jitter/loss/FPS monitoring.

## Interactive Demo

```bash
python -m http.server 3000 --directory demo
```

Open `http://localhost:3000`.

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
