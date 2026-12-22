# Data Channels & Real-Time Messaging Guide

AlvioRelay supports both **signaling-routed room messages** (`data_message` / `data_received`, ready immediately on join) and **WebRTC SCTP DataChannels** inside `alvio-sfu` / `alvio-webrtc` (`Reliable` and `UnreliableLossy` modes).

---

## 1. Reliability Modes

| Mode | Behavior | Ideal Use Cases |
| :--- | :--- | :--- |
| `reliable: true` | In-order guaranteed delivery | Chat messages, raise hand, poll notifications, reactions, control events |
| `reliable: false` | Lowest latency, loss-tolerant | Rapid cursor telemetry, ephemeral laser pointer coordinates |

---

## 2. Using `AlvioRoom.sendData` (`@alviorelay/client`)

```typescript
import { AlvioRoom } from '@alviorelay/client';

const room = new AlvioRoom();

room.on('connected', () => {
  void room.join('engineering-sync', 'Alex');
});

room.on('dataReceived', ({ sourcePeerId, payload }) => {
  console.log(`From ${sourcePeerId}:`, payload);
});

await room.connect('ws://localhost:7880/ws');

// Broadcast reliable chat message
await room.sendData(JSON.stringify({ text: 'Hello everyone!' }), {
  reliable: true,
});

// Unicast to specific peer IDs
await room.sendData('Private ping', {
  destinationPeerIds: ['peer-bob'],
  reliable: true,
});

// Lossy high-frequency event
await room.sendData(JSON.stringify({ x: 0.42, y: 0.71 }), {
  reliable: false,
});
```

---

## 3. Zero-Knowledge Encrypted Chat (E2EE)

For messages the server cannot read, use AES-256-GCM WebCrypto E2EE built into `@alviorelay/client`:

```typescript
const keyId = await room.enableE2ee('shared-room-passphrase');
console.log('E2EE active, keyId:', keyId);

room.on('encryptedMessageReceived', ({ source_peer_name, plaintext, decrypted }) => {
  if (decrypted) {
    console.log(`[E2EE] ${source_peer_name}: ${plaintext}`);
  }
});

await room.sendEncryptedChat('Top secret meeting note');
```

`enableE2ee` derives a room-scoped key via PBKDF2-SHA256 (100,000 iterations) and also attaches SFrame-style media frame encryption when `createEncodedStreams()` is supported by the browser. Calling `leave()` / `disconnect()` / `switchRoom()` clears the active key and restores frame passthrough automatically.
