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
export declare function formatSrtTimestamp(ms: number): string;
export declare function formatTranscriptSrt(entries: CaptionEntry[]): string;
export declare function formatTranscriptTxt(entries: CaptionEntry[]): string;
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
    pushExternalCaption(entry: Omit<CaptionEntry, 'id' | 'timestampMs'> & {
        timestampMs?: number;
    }): CaptionEntry;
    getTranscript(): CaptionEntry[];
    clearTranscript(): void;
    exportSrt(): string;
    exportTxt(): string;
}
//# sourceMappingURL=captions.d.ts.map