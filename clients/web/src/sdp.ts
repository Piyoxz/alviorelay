export interface OpusSdpOptions {
  fec?: boolean;
  dtx?: boolean;
  stereo?: boolean;
  maxAverageBitrate?: number;
  minPtimeMs?: number;
}

/**
 * Tunes Opus `a=fmtp` parameters in an SDP offer/answer for low-latency, loss-resilient voice.
 */
export function optimizeOpusSdp(sdp: string, options: OpusSdpOptions = {}): string {
  const {
    fec = true,
    dtx = true,
    stereo = false,
    maxAverageBitrate = 64000,
    minPtimeMs = 10,
  } = options;

  const lineEnding = sdp.includes('\r\n') ? '\r\n' : '\n';
  const lines = sdp.split(/\r?\n/);

  let opusPt: string | null = null;
  let rtpmapIndex = -1;
  for (let i = 0; i < lines.length; i++) {
    const match = lines[i].match(/^a=rtpmap:(\d+)\s+opus\/48000\/2/i);
    if (match) {
      opusPt = match[1];
      rtpmapIndex = i;
      break;
    }
  }

  if (!opusPt) {
    return sdp;
  }

  const desired = new Map<string, string>([
    ['minptime', String(minPtimeMs)],
    ['useinbandfec', fec ? '1' : '0'],
    ['usedtx', dtx ? '1' : '0'],
    ['stereo', stereo ? '1' : '0'],
    ['sprop-stereo', stereo ? '1' : '0'],
    ['maxaveragebitrate', String(Math.max(8000, Math.round(maxAverageBitrate)))],
  ]);

  const fmtpPrefix = `a=fmtp:${opusPt} `;
  let fmtpIndex = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].startsWith(fmtpPrefix)) {
      fmtpIndex = i;
      break;
    }
  }

  if (fmtpIndex >= 0) {
    const rawParams = lines[fmtpIndex].slice(fmtpPrefix.length).trim();
    const paramMap = new Map<string, string>();
    if (rawParams.length > 0) {
      for (const pair of rawParams.split(';')) {
        const trimmed = pair.trim();
        if (!trimmed) continue;
        const eqIdx = trimmed.indexOf('=');
        if (eqIdx >= 0) {
          paramMap.set(trimmed.slice(0, eqIdx).trim(), trimmed.slice(eqIdx + 1).trim());
        } else {
          paramMap.set(trimmed, '');
        }
      }
    }
    for (const [k, v] of desired.entries()) {
      paramMap.set(k, v);
    }
    const serialized = Array.from(paramMap.entries())
      .map(([k, v]) => (v === '' ? k : `${k}=${v}`))
      .join(';');
    lines[fmtpIndex] = `${fmtpPrefix}${serialized}`;
  } else {
    const serialized = Array.from(desired.entries())
      .map(([k, v]) => `${k}=${v}`)
      .join(';');
    lines.splice(rtpmapIndex + 1, 0, `${fmtpPrefix}${serialized}`);
  }

  return lines.join(lineEnding);
}

/**
 * Returns standard 3-tier simulcast encodings (`q`, `h`, `f`) or a single full-quality encoding.
 */
export function buildSimulcastEncodings(enabled: boolean): RTCRtpEncodingParameters[] {
  if (!enabled) {
    return [
      {
        rid: 'f',
        active: true,
        maxBitrate: 1_500_000,
        scaleResolutionDownBy: 1,
      },
    ];
  }

  return [
    {
      rid: 'q',
      active: true,
      maxBitrate: 150_000,
      scaleResolutionDownBy: 4,
      maxFramerate: 15,
    },
    {
      rid: 'h',
      active: true,
      maxBitrate: 500_000,
      scaleResolutionDownBy: 2,
      maxFramerate: 30,
    },
    {
      rid: 'f',
      active: true,
      maxBitrate: 1_500_000,
      scaleResolutionDownBy: 1,
      maxFramerate: 30,
    },
  ];
}
