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
export declare function formatSrtTimestamp(ms: number): string;
/**
 * Formats finalized caption entries into a standard SubRip (`.srt`) transcript string.
 */
export declare function formatTranscriptSrt(entries: CaptionEntry[]): string;
/**
 * Formats finalized caption entries into a readable plain-text transcript.
 */
export declare function formatTranscriptTxt(entries: CaptionEntry[]): string;
/**
 * Live closed-caption controller backed by the browser Web Speech API with pluggable
 * external STT input (`pushExternalCaption`) for Whisper.cpp / Faster-Whisper / Deepgram.
 */
export declare class AlvioCaptionController {
    private language;
    private maxHistory;
    private autoRestart;
    private onCaption?;
    private onError?;
    private transcript;
    private recognition;
    private running;
    private seq;
    constructor(options?: CaptionOptions);
    static isBrowserSupported(): boolean;
    isRunning(): boolean;
    getLanguage(): string;
    start(peerId: string, peerName: string): boolean;
    stop(): void;
    setLanguage(lang: string, peerId?: string, peerName?: string): void;
    /**
     * Injects a caption from an external STT engine (e.g. Whisper.cpp, Faster-Whisper,
     * Deepgram) or from a remote participant received over WebSocket signaling.
     */
    pushExternalCaption(entry: Omit<CaptionEntry, 'id' | 'timestampMs'> & {
        timestampMs?: number;
    }): CaptionEntry;
    getTranscript(): CaptionEntry[];
    clearTranscript(): void;
    exportSrt(): string;
    exportTxt(): string;
}
//# sourceMappingURL=captions.d.ts.map