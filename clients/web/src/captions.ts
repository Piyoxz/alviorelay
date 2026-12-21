export interface CaptionEntry {
  id: string;
  peerId: string;
  peerName: string;
  text: string;
  language: string;
  isFinal: boolean;
  timestampMs: number;
}

export interface CaptionOptions {
  language?: string;
  maxHistory?: number;
  autoRestart?: boolean;
  onCaption?: (entry: CaptionEntry) => void;
  onError?: (error: string) => void;
}

/**
 * Formats a relative duration in milliseconds as an SRT timestamp (`HH:MM:SS,mmm`).
 */
export function formatSrtTimestamp(ms: number): string {
  const safeMs = Math.max(0, Math.floor(ms));
  const hours = Math.floor(safeMs / 3_600_000);
  const minutes = Math.floor((safeMs % 3_600_000) / 60_000);
  const seconds = Math.floor((safeMs % 60_000) / 1000);
  const millis = safeMs % 1000;
  return (
    String(hours).padStart(2, '0') +
    ':' +
    String(minutes).padStart(2, '0') +
    ':' +
    String(seconds).padStart(2, '0') +
    ',' +
    String(millis).padStart(3, '0')
  );
}

/**
 * Formats finalized caption entries into a standard SubRip (`.srt`) transcript string.
 */
export function formatTranscriptSrt(entries: CaptionEntry[]): string {
  const finals = entries.filter((e) => e.isFinal && e.text.trim().length > 0);
  if (finals.length === 0) return '';

  const baseTs = finals[0].timestampMs;
  const blocks: string[] = [];

  for (let i = 0; i < finals.length; i++) {
    const entry = finals[i];
    const startOffset = Math.max(0, entry.timestampMs - baseTs);
    let endOffset = startOffset + 3000;
    if (i + 1 < finals.length) {
      const nextStart = Math.max(0, finals[i + 1].timestampMs - baseTs);
      if (nextStart > startOffset && nextStart < endOffset) {
        endOffset = Math.max(startOffset + 500, nextStart - 50);
      }
    }
    const text = entry.text.trim();
    const speaker = entry.peerName.trim() || entry.peerId;
    blocks.push(
      `${i + 1}\n${formatSrtTimestamp(startOffset)} --> ${formatSrtTimestamp(endOffset)}\n[${speaker}] ${text}`,
    );
  }

  return blocks.join('\n\n') + '\n';
}

/**
 * Formats finalized caption entries into a readable plain-text transcript.
 */
export function formatTranscriptTxt(entries: CaptionEntry[]): string {
  const finals = entries.filter((e) => e.isFinal && e.text.trim().length > 0);
  if (finals.length === 0) return '';

  return (
    finals
      .map((entry) => {
        const d = new Date(entry.timestampMs);
        const hh = String(d.getHours()).padStart(2, '0');
        const mm = String(d.getMinutes()).padStart(2, '0');
        const ss = String(d.getSeconds()).padStart(2, '0');
        const speaker = entry.peerName.trim() || entry.peerId;
        return `[${hh}:${mm}:${ss}] ${speaker} (${entry.language}): ${entry.text.trim()}`;
      })
      .join('\n') + '\n'
  );
}

/**
 * Live closed-caption controller backed by the browser Web Speech API with pluggable
 * external STT input (`pushExternalCaption`) for Whisper.cpp / Faster-Whisper / Deepgram.
 */
export class AlvioCaptionController {
  private language: string;
  private maxHistory: number;
  private autoRestart: boolean;
  private onCaption?: (entry: CaptionEntry) => void;
  private onError?: (error: string) => void;
  private transcript: CaptionEntry[] = [];
  private recognition: any = null;
  private running = false;
  private seq = 0;

  constructor(options: CaptionOptions = {}) {
    this.language = options.language ?? 'id-ID';
    this.maxHistory = Math.max(1, options.maxHistory ?? 500);
    this.autoRestart = options.autoRestart ?? true;
    this.onCaption = options.onCaption;
    this.onError = options.onError;
  }

  public static isBrowserSupported(): boolean {
    if (typeof window === 'undefined') return false;
    const w = window as any;
    return Boolean(w.SpeechRecognition || w.webkitSpeechRecognition);
  }

  public isRunning(): boolean {
    return this.running;
  }

  public getLanguage(): string {
    return this.language;
  }

  public start(peerId: string, peerName: string): boolean {
    if (!AlvioCaptionController.isBrowserSupported()) {
      return false;
    }

    this.stop();
    const w = window as any;
    const SpeechRec = w.SpeechRecognition || w.webkitSpeechRecognition;
    const recognition = new SpeechRec();
    recognition.continuous = true;
    recognition.interimResults = true;
    recognition.lang = this.language;

    recognition.onresult = (event: any) => {
      for (let i = event.resultIndex; i < event.results.length; i++) {
        const res = event.results[i];
        const text = String(res?.[0]?.transcript ?? '').trim();
        if (!text) continue;
        this.pushExternalCaption({
          peerId,
          peerName,
          text,
          language: this.language,
          isFinal: Boolean(res.isFinal),
        });
      }
    };

    recognition.onerror = (event: any) => {
      const msg = String(event?.error ?? 'speech-recognition-error');
      this.onError?.(msg);
    };

    recognition.onend = () => {
      if (this.running && this.autoRestart && this.recognition === recognition) {
        try {
          recognition.start();
        } catch {
          // Ignore rapid restart race conditions.
        }
      }
    };

    this.recognition = recognition;
    this.running = true;
    try {
      recognition.start();
      return true;
    } catch (err) {
      this.running = false;
      this.recognition = null;
      this.onError?.(String(err));
      return false;
    }
  }

  public stop(): void {
    this.running = false;
    const rec = this.recognition;
    this.recognition = null;
    if (rec) {
      try {
        rec.onend = null;
        rec.stop();
      } catch {
        // Ignore stop error if already stopped.
      }
    }
  }

  public setLanguage(lang: string, peerId?: string, peerName?: string): void {
    this.language = lang || 'id-ID';
    if (this.running && peerId && peerName) {
      this.start(peerId, peerName);
    } else if (this.recognition) {
      this.recognition.lang = this.language;
    }
  }

  /**
   * Injects a caption from an external STT engine (e.g. Whisper.cpp, Faster-Whisper,
   * Deepgram) or from a remote participant received over WebSocket signaling.
   */
  public pushExternalCaption(
    entry: Omit<CaptionEntry, 'id' | 'timestampMs'> & { timestampMs?: number },
  ): CaptionEntry {
    const item: CaptionEntry = {
      id: `cc_${Date.now()}_${++this.seq}`,
      peerId: entry.peerId,
      peerName: entry.peerName,
      text: entry.text.trim(),
      language: entry.language || this.language,
      isFinal: entry.isFinal,
      timestampMs: entry.timestampMs ?? Date.now(),
    };

    if (item.isFinal && item.text.length > 0) {
      this.transcript.push(item);
      if (this.transcript.length > this.maxHistory) {
        this.transcript.splice(0, this.transcript.length - this.maxHistory);
      }
    }

    this.onCaption?.(item);
    return item;
  }

  public getTranscript(): CaptionEntry[] {
    return this.transcript.slice();
  }

  public clearTranscript(): void {
    this.transcript = [];
  }

  public exportSrt(): string {
    return formatTranscriptSrt(this.transcript);
  }

  public exportTxt(): string {
    return formatTranscriptTxt(this.transcript);
  }
}
