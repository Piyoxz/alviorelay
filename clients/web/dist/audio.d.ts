export type AudioStudioProfile = 'studio' | 'broadcast' | 'clean' | 'raw';
export interface AudioMeterSnapshot {
    rmsDb: number;
    levelPercent: number;
    speaking: boolean;
    engine: AudioEngineName;
}
export type AudioEngineName = 'rnnoise-wasm' | 'webaudio-dsp-worklet' | 'webaudio-dsp';
export interface AudioProcessorOptions {
    profile?: AudioStudioProfile;
    rnnoiseWorkletUrl?: string;
    rnnoiseWasmUrl?: string;
    sampleRate?: number;
    gateThresholdDb?: number;
    onMetrics?: (metrics: AudioMeterSnapshot) => void;
}
/**
 * Browser-side 48 kHz Studio Voice DSP chain with optional RNNoise WASM AudioWorklet
 * and zero-CDN inline AudioWorklet fallback.
 */
export declare class AlvioAudioProcessor {
    private ctx;
    private source;
    private highpass;
    private presence;
    private compressor;
    private workletNode;
    private analyser;
    private destination;
    private meterTimer;
    private profile;
    private enabled;
    private engine;
    private options;
    private workletBlobUrl;
    constructor(options?: AudioProcessorOptions);
    getEngineName(): AudioEngineName;
    getProcessedTrack(): MediaStreamTrack | null;
    start(inputStream: MediaStream): Promise<MediaStream>;
    setProfile(profile: AudioStudioProfile): void;
    setEnabled(enabled: boolean): void;
    private applyProfile;
    private startMeter;
    destroy(): void;
}
//# sourceMappingURL=audio.d.ts.map