"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.AlvioAudioProcessor = void 0;
const INLINE_DSP_WORKLET_CODE = `
class AlvioNoiseGateProcessor extends AudioWorkletProcessor {
  static get parameterDescriptors() {
    return [
      { name: 'thresholdDb', defaultValue: -42, minValue: -80, maxValue: -10, automationRate: 'k-rate' },
      { name: 'enabled', defaultValue: 1, minValue: 0, maxValue: 1, automationRate: 'k-rate' }
    ];
  }
  constructor() {
    super();
    this.gain = 1.0;
    this.holdFrames = 0;
  }
  process(inputs, outputs, parameters) {
    const input = inputs[0];
    const output = outputs[0];
    if (!input || input.length === 0) return true;
    const enabled = parameters.enabled[0] > 0.5;
    const thresholdLin = Math.pow(10, parameters.thresholdDb[0] / 20);
    const ch0 = input[0];
    if (!ch0 || ch0.length === 0) return true;
    let sumSq = 0;
    for (let i = 0; i < ch0.length; i++) sumSq += ch0[i] * ch0[i];
    const rms = Math.sqrt(sumSq / Math.max(1, ch0.length));

    let target = 1.0;
    if (enabled) {
      if (rms >= thresholdLin) {
        this.holdFrames = 48;
        target = 1.0;
      } else if (this.holdFrames > 0) {
        this.holdFrames--;
        target = 1.0;
      } else {
        target = 0.04;
      }
    }
    const coeff = target > this.gain ? 0.35 : 0.06;
    const startGain = this.gain;
    let endGain = startGain;
    for (let ch = 0; ch < output.length; ch++) {
      const inBuf = input[ch] || ch0;
      const outBuf = output[ch];
      let g = startGain;
      for (let i = 0; i < outBuf.length; i++) {
        g += coeff * (target - g);
        outBuf[i] = inBuf[i] * g;
      }
      if (ch === 0) endGain = g;
    }
    this.gain = endGain;
    return true;
  }
}
registerProcessor('alvio-noise-gate-processor', AlvioNoiseGateProcessor);
`;
class AlvioAudioProcessor {
    ctx = null;
    source = null;
    highpass = null;
    presence = null;
    compressor = null;
    workletNode = null;
    analyser = null;
    destination = null;
    meterTimer = null;
    profile;
    enabled = true;
    engine = 'webaudio-dsp';
    options;
    workletBlobUrl = null;
    startToken = 0;
    constructor(options = {}) {
        this.options = options;
        this.profile = options.profile ?? 'studio';
    }
    getEngineName() {
        return this.engine;
    }
    getProcessedTrack() {
        return this.destination?.stream.getAudioTracks()[0] ?? null;
    }
    async start(inputStream) {
        this.destroy();
        const token = ++this.startToken;
        const AudioCtx = window.AudioContext || window.webkitAudioContext;
        const ctx = new AudioCtx({ sampleRate: this.options.sampleRate ?? 48000 });
        this.ctx = ctx;
        this.source = ctx.createMediaStreamSource(inputStream);
        this.highpass = ctx.createBiquadFilter();
        this.highpass.type = 'highpass';
        this.presence = ctx.createBiquadFilter();
        this.presence.type = 'peaking';
        this.presence.frequency.value = 3200;
        this.presence.Q.value = 1.0;
        this.compressor = ctx.createDynamicsCompressor();
        this.analyser = ctx.createAnalyser();
        this.analyser.fftSize = 512;
        this.destination = ctx.createMediaStreamDestination();
        let middleNode = this.highpass;
        if (ctx.audioWorklet) {
            if (this.options.rnnoiseWorkletUrl) {
                try {
                    await ctx.audioWorklet.addModule(this.options.rnnoiseWorkletUrl);
                    if (this.startToken !== token || this.ctx !== ctx) {
                        return inputStream;
                    }
                    this.workletNode = new AudioWorkletNode(ctx, 'rnnoise-processor', {
                        processorOptions: { wasmUrl: this.options.rnnoiseWasmUrl },
                    });
                    this.engine = 'rnnoise-wasm';
                }
                catch {
                    this.workletNode = null;
                }
            }
            if (this.startToken !== token || this.ctx !== ctx) {
                return inputStream;
            }
            if (!this.workletNode) {
                try {
                    const blob = new Blob([INLINE_DSP_WORKLET_CODE], { type: 'application/javascript' });
                    const blobUrl = URL.createObjectURL(blob);
                    this.workletBlobUrl = blobUrl;
                    await ctx.audioWorklet.addModule(blobUrl);
                    if (this.startToken !== token || this.ctx !== ctx) {
                        URL.revokeObjectURL(blobUrl);
                        if (this.workletBlobUrl === blobUrl)
                            this.workletBlobUrl = null;
                        return inputStream;
                    }
                    this.workletNode = new AudioWorkletNode(ctx, 'alvio-noise-gate-processor');
                    this.engine = 'webaudio-dsp-worklet';
                }
                catch {
                    this.workletNode = null;
                    this.engine = 'webaudio-dsp';
                }
            }
        }
        if (this.startToken !== token || this.ctx !== ctx) {
            return inputStream;
        }
        this.source.connect(this.highpass);
        if (this.workletNode) {
            this.highpass.connect(this.workletNode);
            middleNode = this.workletNode;
        }
        middleNode.connect(this.presence);
        this.presence.connect(this.compressor);
        this.compressor.connect(this.analyser);
        this.analyser.connect(this.destination);
        this.applyProfile();
        this.startMeter();
        if (ctx.state === 'suspended') {
            await ctx.resume().catch(() => { });
        }
        return this.destination?.stream ?? inputStream;
    }
    setProfile(profile) {
        this.profile = profile;
        this.applyProfile();
    }
    setEnabled(enabled) {
        this.enabled = enabled;
        this.applyProfile();
    }
    applyProfile() {
        if (!this.ctx || !this.highpass || !this.presence || !this.compressor)
            return;
        const now = this.ctx.currentTime;
        const active = this.enabled && this.profile !== 'raw';
        if (!active) {
            this.highpass.frequency.setTargetAtTime(10, now, 0.02);
            this.presence.gain.setTargetAtTime(0, now, 0.02);
            this.compressor.threshold.setTargetAtTime(0, now, 0.02);
            this.compressor.ratio.setTargetAtTime(1, now, 0.02);
        }
        else if (this.profile === 'broadcast') {
            this.highpass.frequency.setTargetAtTime(95, now, 0.02);
            this.presence.gain.setTargetAtTime(3.0, now, 0.02);
            this.compressor.threshold.setTargetAtTime(-24, now, 0.02);
            this.compressor.knee.setTargetAtTime(8, now, 0.02);
            this.compressor.ratio.setTargetAtTime(4.5, now, 0.02);
        }
        else if (this.profile === 'clean') {
            this.highpass.frequency.setTargetAtTime(80, now, 0.02);
            this.presence.gain.setTargetAtTime(1.0, now, 0.02);
            this.compressor.threshold.setTargetAtTime(-12, now, 0.02);
            this.compressor.ratio.setTargetAtTime(1.5, now, 0.02);
        }
        else {
            this.highpass.frequency.setTargetAtTime(85, now, 0.02);
            this.presence.gain.setTargetAtTime(2.0, now, 0.02);
            this.compressor.threshold.setTargetAtTime(-18, now, 0.02);
            this.compressor.knee.setTargetAtTime(10, now, 0.02);
            this.compressor.ratio.setTargetAtTime(3.0, now, 0.02);
        }
        if (this.workletNode && this.engine === 'rnnoise-wasm') {
            const enabledParam = this.workletNode.parameters.get('enabled');
            if (enabledParam) {
                enabledParam.setValueAtTime(active ? 1 : 0, now);
            }
            this.workletNode.port.postMessage({ type: 'setEnabled', enabled: active });
        }
        if (this.workletNode && this.engine === 'webaudio-dsp-worklet') {
            const enabledParam = this.workletNode.parameters.get('enabled');
            const thresholdParam = this.workletNode.parameters.get('thresholdDb');
            if (enabledParam) {
                enabledParam.setValueAtTime(active && this.profile !== 'clean' ? 1 : 0, now);
            }
            if (thresholdParam) {
                const th = this.options.gateThresholdDb ?? (this.profile === 'broadcast' ? -38 : -42);
                thresholdParam.setValueAtTime(th, now);
            }
        }
    }
    startMeter() {
        if (!this.analyser || !this.options.onMetrics)
            return;
        const data = new Float32Array(this.analyser.fftSize);
        this.meterTimer = setInterval(() => {
            if (!this.analyser || !this.options.onMetrics)
                return;
            this.analyser.getFloatTimeDomainData(data);
            let sumSq = 0;
            for (let i = 0; i < data.length; i++)
                sumSq += data[i] * data[i];
            const rms = Math.sqrt(sumSq / data.length);
            const rmsDb = rms <= 1e-5 ? -90 : Math.max(-90, 20 * Math.log10(rms));
            const levelPercent = Math.min(100, Math.max(0, Math.round(((rmsDb + 60) / 54) * 100)));
            this.options.onMetrics({
                rmsDb: Math.round(rmsDb * 10) / 10,
                levelPercent,
                speaking: rmsDb > -40,
                engine: this.engine,
            });
        }, 80);
    }
    destroy() {
        this.startToken++;
        if (this.meterTimer) {
            clearInterval(this.meterTimer);
            this.meterTimer = null;
        }
        this.source?.disconnect();
        this.highpass?.disconnect();
        this.workletNode?.disconnect();
        this.presence?.disconnect();
        this.compressor?.disconnect();
        this.analyser?.disconnect();
        if (this.ctx) {
            this.ctx.close().catch(() => { });
            this.ctx = null;
        }
        if (this.workletBlobUrl) {
            URL.revokeObjectURL(this.workletBlobUrl);
            this.workletBlobUrl = null;
        }
        this.source = null;
        this.highpass = null;
        this.workletNode = null;
        this.presence = null;
        this.compressor = null;
        this.analyser = null;
        this.destination = null;
    }
}
exports.AlvioAudioProcessor = AlvioAudioProcessor;
//# sourceMappingURL=audio.js.map