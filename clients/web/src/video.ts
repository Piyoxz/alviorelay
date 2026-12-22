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
  mediapipeWasmUrl?: string;
  mediapipeModelUrl?: string;
}

export interface VideoProcessorStatus {
  engine: VideoEngineName;
  fps: number;
  avgFrameMs: number;
  mode: VideoEffectMode;
}

const DEFAULT_MEDIAPIPE_VISION =
  'https://cdn.jsdelivr.net/npm/@mediapipe/tasks-vision@0.10.14/vision_bundle.mjs';
const DEFAULT_MEDIAPIPE_WASM =
  'https://cdn.jsdelivr.net/npm/@mediapipe/tasks-vision@0.10.14/wasm';
const DEFAULT_SELFIE_MODEL =
  'https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter/float16/latest/selfie_segmenter.tflite';

export class AlvioVideoProcessor {
  private options: Required<
    Pick<
      VideoProcessorOptions,
      'mode' | 'blurStrengthPx' | 'backgroundPreset' | 'arPreset' | 'displayName' | 'lowLightBoost' | 'targetFps'
    >
  > &
    VideoProcessorOptions;

  private sourceVideo: HTMLVideoElement | null = null;
  private outCanvas: HTMLCanvasElement | null = null;
  private outCtx: CanvasRenderingContext2D | null = null;
  private maskCanvas: HTMLCanvasElement | null = null;
  private maskCtx: CanvasRenderingContext2D | null = null;
  private tmpMaskCanvas: HTMLCanvasElement | null = null;
  private tmpMaskCtx: CanvasRenderingContext2D | null = null;
  private outputStream: MediaStream | null = null;
  private bgImage: HTMLImageElement | null = null;
  private segmenter: any = null;
  private segmenterLoading = false;
  private engine: VideoEngineName = 'canvas-offline';
  private rafId: number | null = null;
  private lastRenderTs = 0;
  private avgFrameMs = 0;
  private measuredFps = 0;
  private frameCounter = 0;
  private fpsWindowStart = 0;
  private maskScale = 1.0;

  constructor(options: VideoProcessorOptions = {}) {
    this.options = {
      mode: options.mode ?? 'none',
      blurStrengthPx: options.blurStrengthPx ?? 14,
      backgroundPreset: options.backgroundPreset ?? 'office',
      arPreset: options.arPreset ?? 'studio-hud',
      displayName: options.displayName ?? 'Alvio User',
      lowLightBoost: options.lowLightBoost ?? false,
      targetFps: options.targetFps ?? 30,
      backgroundImageUrl: options.backgroundImageUrl,
      mediapipeVisionUrl: options.mediapipeVisionUrl,
      mediapipeWasmUrl: options.mediapipeWasmUrl,
      mediapipeModelUrl: options.mediapipeModelUrl,
    };
  }

  public start(inputStream: MediaStream): MediaStream {
    this.destroy();

    this.sourceVideo = document.createElement('video');
    this.sourceVideo.srcObject = inputStream;
    this.sourceVideo.muted = true;
    this.sourceVideo.playsInline = true;
    this.sourceVideo.play().catch(() => {});

    this.outCanvas = document.createElement('canvas');
    this.outCanvas.width = 1280;
    this.outCanvas.height = 720;
    this.outCtx = this.outCanvas.getContext('2d');

    this.maskCanvas = document.createElement('canvas');
    this.maskCanvas.width = 320;
    this.maskCanvas.height = 180;
    this.maskCtx = this.maskCanvas.getContext('2d');

    if (this.options.backgroundImageUrl) {
      this.loadImageUrl(this.options.backgroundImageUrl);
    }

    if (this.options.mode !== 'none') {
      void this.ensureSegmenter();
    }

    this.fpsWindowStart = performance.now();
    this.rafId = requestAnimationFrame((ts) => this.renderLoop(ts));
    this.outputStream = this.outCanvas.captureStream(this.options.targetFps);
    return this.outputStream;
  }

  public setOptions(partial: Partial<VideoProcessorOptions>): void {
    this.options = { ...this.options, ...partial };
    if (partial.backgroundImageUrl) {
      this.loadImageUrl(partial.backgroundImageUrl);
    }
    if (partial.mode && partial.mode !== 'none' && !this.segmenter) {
      void this.ensureSegmenter();
    }
  }

  public setCustomBackground(source: HTMLImageElement | string): void {
    if (typeof source === 'string') {
      this.loadImageUrl(source);
    } else {
      this.bgImage = source;
    }
    this.options.mode = 'image';
    if (!this.segmenter) {
      void this.ensureSegmenter();
    }
  }

  public getStatus(): VideoProcessorStatus {
    return {
      engine: this.engine,
      fps: this.measuredFps,
      avgFrameMs: Math.round(this.avgFrameMs * 10) / 10,
      mode: this.options.mode,
    };
  }

  private loadImageUrl(url: string): void {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      this.bgImage = img;
    };
    img.src = url;
  }

  private async ensureSegmenter(): Promise<void> {
    if (this.segmenter || this.segmenterLoading) return;
    this.segmenterLoading = true;
    try {
      const visionUrl = this.options.mediapipeVisionUrl ?? DEFAULT_MEDIAPIPE_VISION;
      const dynamicImport = new Function('u', 'return import(u)') as (u: string) => Promise<any>;
      const vision = await dynamicImport(visionUrl);
      const fileset = await vision.FilesetResolver.forVisionTasks(
        this.options.mediapipeWasmUrl ?? DEFAULT_MEDIAPIPE_WASM,
      );
      this.segmenter = await vision.ImageSegmenter.createFromOptions(fileset, {
        baseOptions: {
          modelAssetPath: this.options.mediapipeModelUrl ?? DEFAULT_SELFIE_MODEL,
          delegate: 'GPU',
        },
        runningMode: 'VIDEO',
        outputCategoryMask: false,
        outputConfidenceMasks: true,
      });
      this.engine = 'mediapipe-gpu';
    } catch {
      this.engine = 'canvas-offline';
    } finally {
      this.segmenterLoading = false;
    }
  }

  private renderLoop(ts: number): void {
    const minInterval = 1000 / Math.max(10, this.options.targetFps);
    if (ts - this.lastRenderTs >= minInterval) {
      const start = performance.now();
      this.renderFrame(ts);
      const elapsed = performance.now() - start;
      this.avgFrameMs = this.avgFrameMs === 0 ? elapsed : this.avgFrameMs * 0.85 + elapsed * 0.15;

      if (this.avgFrameMs > minInterval * 0.9 && this.maskScale > 0.5) {
        this.maskScale = Math.max(0.5, this.maskScale - 0.1);
      } else if (this.avgFrameMs < minInterval * 0.45 && this.maskScale < 1.0) {
        this.maskScale = Math.min(1.0, this.maskScale + 0.05);
      }

      this.frameCounter++;
      if (ts - this.fpsWindowStart >= 1000) {
        this.measuredFps = this.frameCounter;
        this.frameCounter = 0;
        this.fpsWindowStart = ts;
      }
      this.lastRenderTs = ts;
    }

    this.rafId = requestAnimationFrame((nextTs) => this.renderLoop(nextTs));
  }

  private renderFrame(ts: number): void {
    if (!this.sourceVideo || !this.outCanvas || !this.outCtx || !this.maskCanvas || !this.maskCtx) {
      return;
    }
    if (this.sourceVideo.readyState < 2) return;

    const w = this.sourceVideo.videoWidth || 1280;
    const h = this.sourceVideo.videoHeight || 720;
    if (w < 8 || h < 8) return;
    if (this.outCanvas.width !== w || this.outCanvas.height !== h) {
      this.outCanvas.width = w;
      this.outCanvas.height = h;
    }

    const ctx = this.outCtx;
    const filter = this.options.lowLightBoost ? 'brightness(1.18) contrast(1.08) saturate(1.1)' : 'none';

    if (this.options.mode === 'none') {
      ctx.save();
      ctx.filter = filter;
      ctx.drawImage(this.sourceVideo, 0, 0, w, h);
      ctx.restore();
      return;
    }

    if (this.options.mode === 'blur') {
      ctx.save();
      ctx.filter = `blur(${this.options.blurStrengthPx}px) brightness(0.92)`;
      ctx.drawImage(this.sourceVideo, -20, -20, w + 40, h + 40);
      ctx.restore();
    } else if (this.options.mode === 'image' && this.bgImage) {
      ctx.drawImage(this.bgImage, 0, 0, w, h);
    } else {
      this.drawProceduralBackdrop(ctx, w, h, this.options.backgroundPreset);
    }

    const mw = Math.max(160, Math.round(320 * this.maskScale));
    const mh = Math.max(90, Math.round(180 * this.maskScale));
    if (this.maskCanvas.width !== mw || this.maskCanvas.height !== mh) {
      this.maskCanvas.width = mw;
      this.maskCanvas.height = mh;
    }

    this.maskCtx.save();
    this.maskCtx.clearRect(0, 0, mw, mh);
    this.maskCtx.filter = filter;
    this.maskCtx.drawImage(this.sourceVideo, 0, 0, mw, mh);
    this.maskCtx.globalCompositeOperation = 'destination-in';

    let usedMpMask = false;
    if (this.segmenter) {
      let result: any = null;
      let mask: any = null;
      try {
        result = this.segmenter.segmentForVideo(this.sourceVideo, ts);
        mask = result?.confidenceMasks?.[0];
        if (mask && typeof mask.getAsFloat32Array === 'function') {
          const floats: Float32Array = mask.getAsFloat32Array();
          if (!this.tmpMaskCanvas) {
            this.tmpMaskCanvas = document.createElement('canvas');
            this.tmpMaskCtx = this.tmpMaskCanvas.getContext('2d');
          }
          if (
            this.tmpMaskCanvas.width !== mask.width ||
            this.tmpMaskCanvas.height !== mask.height
          ) {
            this.tmpMaskCanvas.width = mask.width;
            this.tmpMaskCanvas.height = mask.height;
          }
          const imgData = this.tmpMaskCtx?.createImageData(mask.width, mask.height);
          if (imgData && this.tmpMaskCtx) {
            for (let i = 0; i < floats.length; i++) {
              const alpha = Math.round(Math.min(1, Math.max(0, floats[i])) * 255);
              imgData.data[i * 4 + 3] = alpha;
            }
            this.tmpMaskCtx.putImageData(imgData, 0, 0);
            this.maskCtx.drawImage(this.tmpMaskCanvas, 0, 0, mw, mh);
            usedMpMask = true;
          }
        }
      } catch {
        this.engine = 'canvas-offline';
      } finally {
        if (mask && typeof mask.close === 'function') mask.close();
        if (result && typeof result.close === 'function') result.close();
      }
    }

    if (!usedMpMask) {
      const grad = this.maskCtx.createRadialGradient(
        mw * 0.5,
        mh * 0.48,
        mw * 0.16,
        mw * 0.5,
        mh * 0.52,
        mw * 0.44,
      );
      grad.addColorStop(0, 'rgba(255,255,255,1)');
      grad.addColorStop(0.75, 'rgba(255,255,255,0.95)');
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      this.maskCtx.fillStyle = grad;
      this.maskCtx.fillRect(0, 0, mw, mh);
    }
    this.maskCtx.restore();

    ctx.drawImage(this.maskCanvas, 0, 0, w, h);

    if (this.options.mode === 'ar') {
      this.drawArOverlay(ctx, w, h);
    }
  }

  private drawProceduralBackdrop(
    ctx: CanvasRenderingContext2D,
    w: number,
    h: number,
    preset: BackgroundPreset,
  ): void {
    const grad = ctx.createLinearGradient(0, 0, w, h);
    if (preset === 'cyberpunk') {
      grad.addColorStop(0, '#0f0728');
      grad.addColorStop(0.5, '#1b114a');
      grad.addColorStop(1, '#052b3f');
    } else if (preset === 'sunset') {
      grad.addColorStop(0, '#2e1042');
      grad.addColorStop(0.55, '#8c2b4a');
      grad.addColorStop(1, '#f28b50');
    } else if (preset === 'minimal') {
      grad.addColorStop(0, '#101827');
      grad.addColorStop(1, '#1e293b');
    } else {
      grad.addColorStop(0, '#0d172a');
      grad.addColorStop(0.5, '#1a2740');
      grad.addColorStop(1, '#0f2027');
    }
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);

    ctx.strokeStyle =
      preset === 'cyberpunk' ? 'rgba(0, 229, 255, 0.22)' : 'rgba(255, 255, 255, 0.06)';
    ctx.lineWidth = 2;
    const step = Math.round(w / 16);
    for (let x = 0; x < w; x += step) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
      ctx.stroke();
    }
  }

  private drawArOverlay(ctx: CanvasRenderingContext2D, w: number, h: number): void {
    ctx.save();
    if (this.options.arPreset === 'neon-rim' || this.options.arPreset === 'studio-hud') {
      ctx.strokeStyle = 'rgba(0, 229, 255, 0.55)';
      ctx.lineWidth = 4;
      ctx.strokeRect(18, 18, w - 36, h - 36);
    }

    const padX = 28;
    const barH = 54;
    const barY = h - barH - 28;
    ctx.fillStyle = 'rgba(8, 13, 25, 0.78)';
    ctx.fillRect(padX, barY, Math.min(420, w * 0.45), barH);
    ctx.fillStyle = '#00e5ff';
    ctx.fillRect(padX, barY, 5, barH);
    ctx.fillStyle = '#f8fafc';
    ctx.font = 'bold 20px Inter, sans-serif';
    ctx.fillText(this.options.displayName, padX + 18, barY + 28);
    ctx.fillStyle = '#94a3b8';
    ctx.font = '12px Inter, sans-serif';
    ctx.fillText('ALVIO AR STUDIO • HD', padX + 18, barY + 46);

    if (this.options.arPreset === 'studio-hud') {
      ctx.fillStyle = 'rgba(0, 230, 118, 0.9)';
      ctx.beginPath();
      ctx.arc(w - 92, 44, 6, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = '#e2e8f0';
      ctx.font = 'bold 13px Inter, sans-serif';
      ctx.fillText('LIVE AR', w - 80, 49);
    }
    ctx.restore();
  }

  public destroy(): void {
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
    if (this.sourceVideo) {
      this.sourceVideo.srcObject = null;
      this.sourceVideo = null;
    }
    if (this.segmenter && typeof this.segmenter.close === 'function') {
      this.segmenter.close();
    }
    if (this.outputStream) {
      this.outputStream.getTracks().forEach((t) => t.stop());
      this.outputStream = null;
    }
    this.segmenter = null;
    this.outCanvas = null;
    this.outCtx = null;
    this.maskCanvas = null;
    this.maskCtx = null;
    this.tmpMaskCanvas = null;
    this.tmpMaskCtx = null;
  }
}
