export type VideoEffectMode = 'none' | 'blur' | 'image' | 'ar';
export type BackgroundPreset = 'office' | 'cyberpunk' | 'sunset' | 'minimal';
export type ArPreset = 'studio-hud' | 'neon-rim' | 'clean-badge';
export type VideoEngineName = 'mediapipe-gpu' | 'canvas-offline';
export interface VideoProcessorOptions {
    mode?: VideoEffectMode;
    blurStrengthPx?: number;
    backgroundImageUrl?: string;
    backgroundPreset?: BackgroundPreset;
    arPreset?: ArPreset;
    displayName?: string;
    lowLightBoost?: boolean;
    targetFps?: number;
    mediapipeVisionUrl?: string;
    mediapipeModelUrl?: string;
}
export interface VideoProcessorStatus {
    engine: VideoEngineName;
    fps: number;
    avgFrameMs: number;
    mode: VideoEffectMode;
}
/**
 * Virtual Background, Bokeh Blur, Low-Light Boost, and AR Studio overlay processor.
 * Uses MediaPipe Tasks Vision (Apache-2.0, GPU WebGL) when available and gracefully falls back
 * to an offline Canvas2D engine when offline or without WebGL.
 */
export declare class AlvioVideoProcessor {
    private options;
    private sourceVideo;
    private outCanvas;
    private outCtx;
    private maskCanvas;
    private maskCtx;
    private bgImage;
    private segmenter;
    private segmenterLoading;
    private engine;
    private rafId;
    private lastRenderTs;
    private avgFrameMs;
    private measuredFps;
    private frameCounter;
    private fpsWindowStart;
    private maskScale;
    constructor(options?: VideoProcessorOptions);
    start(inputStream: MediaStream): MediaStream;
    setOptions(partial: Partial<VideoProcessorOptions>): void;
    setCustomBackground(source: HTMLImageElement | string): void;
    getStatus(): VideoProcessorStatus;
    private loadImageUrl;
    private ensureSegmenter;
    private renderLoop;
    private renderFrame;
    private drawProceduralBackdrop;
    private drawArOverlay;
    destroy(): void;
}
//# sourceMappingURL=video.d.ts.map