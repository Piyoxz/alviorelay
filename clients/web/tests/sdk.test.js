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
  assert.equal(single[0].rid, 'f');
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

  // Interim captions emit live but are excluded from finalized transcript.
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
