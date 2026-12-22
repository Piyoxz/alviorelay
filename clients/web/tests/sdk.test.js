const test = require('node:test');
const assert = require('node:assert/strict');
const {
  optimizeOpusSdp,
  buildSimulcastEncodings,
  computeMosScore,
  classifyQuality,
  AlvioCaptionController,
  formatSrtTimestamp,
  formatTranscriptSrt,
  formatTranscriptTxt,
  AlvioE2eeManager,
  AlvioWhiteboardController,
  AlvioRoom,
} = require('../dist/index.js');

test('optimizeOpusSdp updates existing fmtp parameters cleanly', () => {
  const sdp = [
    'v=0',
    'm=audio 9 UDP/TLS/RTP/SAVPF 111',
    'a=rtpmap:111 opus/48000/2',
    'a=fmtp:111 minptime=20;useinbandfec=0',
  ].join('\r\n');

  const out = optimizeOpusSdp(sdp, { fec: true, dtx: true, maxAverageBitrate: 48000 });
  assert.match(out, /useinbandfec=1/);
  assert.match(out, /usedtx=1/);
  assert.match(out, /minptime=10/);
  assert.match(out, /maxaveragebitrate=48000/);
  assert.equal((out.match(/useinbandfec=/g) || []).length, 1);
});

test('optimizeOpusSdp inserts fmtp line when missing', () => {
  const sdp = ['v=0', 'a=rtpmap:111 opus/48000/2'].join('\n');
  const out = optimizeOpusSdp(sdp);
  assert.match(out, /a=fmtp:111 .*useinbandfec=1/);
  assert.match(out, /usedtx=1/);
});

test('buildSimulcastEncodings returns 3-layer q/h/f or single f', () => {
  const multi = buildSimulcastEncodings(true);
  assert.equal(multi.length, 3);
  assert.deepEqual(
    multi.map((e) => e.rid),
    ['q', 'h', 'f'],
  );

  const single = buildSimulcastEncodings(false);
  assert.equal(single.length, 1);
  assert.equal(single[0].rid, undefined);
  assert.equal(single[0].active, true);
});

test('computeMosScore and classifyQuality behave realistically', () => {
  const great = computeMosScore(18, 2, 0);
  assert.ok(great >= 4.0);
  assert.equal(classifyQuality(great, 0), 'excellent');

  const poor = computeMosScore(350, 45, 0.15);
  assert.ok(poor < 2.8);
  assert.equal(classifyQuality(poor, 0.15), 'poor');
});

test('AlvioRoom maintains backwards-compatible construction', () => {
  const room = new AlvioRoom();
  assert.equal(room.getState(), 'disconnected');
  assert.deepEqual(room.getPeers(), []);
  assert.deepEqual(room.getTracks(), []);
  assert.equal(room.getPeerConnection(), null);
  assert.equal(typeof room.sendCaption, 'function');
  assert.equal(typeof room.startRecording, 'function');
  assert.equal(typeof room.stopRecording, 'function');
});

test('AlvioCaptionController tracks history cap and exports SRT/TXT cleanly', () => {
  const received = [];
  const cc = new AlvioCaptionController({
    language: 'id-ID',
    maxHistory: 2,
    onCaption: (entry) => received.push(entry),
  });

  cc.pushExternalCaption({
    peerId: 'p1',
    peerName: 'Alice',
    text: 'Halo se...',
    language: 'id-ID',
    isFinal: false,
    timestampMs: 1_000,
  });
  cc.pushExternalCaption({
    peerId: 'p1',
    peerName: 'Alice',
    text: 'Pertama',
    language: 'id-ID',
    isFinal: true,
    timestampMs: 1_000,
  });
  cc.pushExternalCaption({
    peerId: 'p2',
    peerName: 'Bob',
    text: 'Kedua',
    language: 'id-ID',
    isFinal: true,
    timestampMs: 3_000,
  });
  cc.pushExternalCaption({
    peerId: 'p1',
    peerName: 'Alice',
    text: 'Ketiga',
    language: 'id-ID',
    isFinal: true,
    timestampMs: 5_500,
  });

  assert.equal(received.length, 4);
  const transcript = cc.getTranscript();
  assert.equal(transcript.length, 2);
  assert.equal(transcript[0].text, 'Kedua');
  assert.equal(transcript[1].text, 'Ketiga');

  assert.equal(formatSrtTimestamp(3_661_250), '01:01:01,250');

  const srt = formatTranscriptSrt(transcript);
  assert.match(srt, /^1\n00:00:00,000 --> 00:00:02,450\n\[Bob\] Kedua/m);
  assert.match(srt, /2\n00:00:02,500 --> 00:00:05,500\n\[Alice\] Ketiga/m);

  const txt = formatTranscriptTxt(transcript);
  assert.match(txt, /Bob \(id-ID\): Kedua/);
  assert.match(txt, /Alice \(id-ID\): Ketiga/);
  assert.equal(cc.exportSrt(), srt);
  assert.equal(cc.exportTxt(), txt);
});

test('AlvioE2eeManager encrypts/decrypts chat and SFrame media frames with tamper detection', async () => {
  const alice = new AlvioE2eeManager();
  const bob = new AlvioE2eeManager();

  const kidA = await alice.setRoomPassphrase('room-e2ee', 'RahasiaTim2026!');
  const kidB = await bob.setRoomPassphrase('room-e2ee', 'RahasiaTim2026!');
  assert.equal(kidA, kidB);

  const enc = await alice.encryptText('Rapat rahasia jam 10 pagi 🔒');
  const dec = await bob.decryptText(enc);
  assert.equal(dec, 'Rapat rahasia jam 10 pagi 🔒');

  const eve = new AlvioE2eeManager();
  await eve.setRoomPassphrase('room-e2ee', 'SalahPassword!');
  await assert.rejects(() => eve.decryptText(enc));

  const frame = new Uint8Array([0x96, 0x01, 0x02, 0x03, 0x04, 0x55, 0xaa]);
  const sframe = await alice.encryptMediaFrame(frame, 42);
  assert.ok(sframe.byteLength === frame.byteLength + 5 + 16);
  const plainFrame = await bob.decryptMediaFrame(sframe);
  assert.deepEqual(Array.from(plainFrame), Array.from(frame));

  const tampered = new Uint8Array(sframe);
  tampered[tampered.length - 1] ^= 0xff;
  await assert.rejects(() => bob.decryptMediaFrame(tampered));
});

test('AlvioWhiteboardController manages ops, undo, clear, snapshot, and history cap', () => {
  const wb = new AlvioWhiteboardController({ maxHistory: 2 });
  wb.applyOp({ id: '1', peer_id: 'a', kind: 'stroke', payload: { points: [[0, 0], [5, 5]] }, timestamp_ms: 1 });
  wb.applyOp({ id: '2', peer_id: 'b', kind: 'rect', payload: { from: [1, 1], to: [10, 10] }, timestamp_ms: 2 });
  wb.applyOp({ id: '3', peer_id: 'a', kind: 'line', payload: { from: [0, 0], to: [3, 4] }, timestamp_ms: 3 });

  assert.deepEqual(wb.getOps().map((o) => o.id), ['2', '3']);

  wb.undoLocal('a');
  assert.deepEqual(wb.getOps().map((o) => o.id), ['2']);

  wb.clear('a');
  assert.equal(wb.getOps().length, 0);

  wb.applySnapshot([
    { id: 's1', peer_id: 'x', kind: 'stroke', payload: {}, timestamp_ms: 10 },
    { id: 's2', peer_id: 'y', kind: 'cursor', payload: {}, timestamp_ms: 11 },
  ]);
  assert.deepEqual(wb.getOps().map((o) => o.id), ['s1']);
});

test('AlvioRoom exposes v0.3.0 moderation, breakout, E2EE, and whiteboard APIs', () => {
  const room = new AlvioRoom();
  for (const method of [
    'kickPeer',
    'mutePeer',
    'setRoomLock',
    'setLobbyEnabled',
    'approveWaitingPeer',
    'rejectWaitingPeer',
    'updatePeerRole',
    'createBreakoutRooms',
    'assignBreakoutPeer',
    'broadcastToBreakouts',
    'closeBreakoutRooms',
    'switchRoom',
    'enableE2ee',
    'sendEncryptedChat',
    'announceE2eeKey',
    'sendWhiteboardOp',
    'requestWhiteboardSync',
    'createPoll',
    'votePoll',
    'closePoll',
    'requestPollsSync',
    'setSpotlight',
    'pinMessage',
    'unpinMessage',
    'sendLobbyMessage',
  ]) {
    assert.equal(typeof room[method], 'function', `Missing AlvioRoom.${method}`);
  }
});

test('AlvioE2eeManager passes frames through after clear()', async () => {
  const e2ee = new AlvioE2eeManager();
  await e2ee.setRoomPassphrase('room-clear', 'SecretPass!');
  let transformFn = null;
  const sender = {
    createEncodedStreams() {
      return {
        readable: {
          pipeThrough(t) {
            transformFn = t.transform;
            return { pipeTo: () => Promise.resolve() };
          },
        },
        writable: {},
      };
    },
  };
  const fakePc = { getSenders: () => [sender], getReceivers: () => [] };
  const origTransformStream = globalThis.TransformStream;
  globalThis.TransformStream = class {
    constructor(spec) {
      this.transform = spec.transform;
    }
  };
  try {
    assert.equal(e2ee.attachToPeerConnection(fakePc), true);
    e2ee.clear();
    const out = [];
    const chunk = { data: new Uint8Array([1, 2, 3, 4]).buffer };
    await transformFn(chunk, { enqueue: (c) => out.push(c) });
    assert.equal(out.length, 1);
    assert.deepEqual(Array.from(new Uint8Array(out[0].data)), [1, 2, 3, 4]);
  } finally {
    globalThis.TransformStream = origTransformStream;
  }
});
