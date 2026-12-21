"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.RtcQualityMonitor = void 0;
exports.computeMosScore = computeMosScore;
exports.classifyQuality = classifyQuality;
/**
 * Computes an estimated Mean Opinion Score (1.0 - 4.5) using a simplified ITU-T G.107 E-Model.
 */
function computeMosScore(rttMs, jitterMs, lossRatio) {
    const effectiveLatency = Math.max(0, rttMs) * 0.5 + Math.max(0, jitterMs) * 2.0 + 10.0;
    let r = effectiveLatency < 160
        ? 93.2 - effectiveLatency / 40.0
        : 93.2 - (effectiveLatency - 120.0) / 10.0;
    const lossPercent = Math.min(1, Math.max(0, lossRatio)) * 100.0;
    r = Math.min(100, Math.max(0, r - lossPercent * 2.5));
    const mos = r <= 0 ? 1.0 : 1.0 + 0.035 * r + 7.0e-6 * r * (r - 60.0) * (100.0 - r);
    return Math.round(Math.min(4.5, Math.max(1.0, mos)) * 100) / 100;
}
function classifyQuality(mos, lossRatio) {
    if (mos >= 4.0 && lossRatio < 0.02)
        return 'excellent';
    if (mos >= 3.5 && lossRatio < 0.05)
        return 'good';
    if (mos >= 2.8 && lossRatio < 0.12)
        return 'fair';
    return 'poor';
}
class RtcQualityMonitor {
    timer = null;
    prevTimestamp = 0;
    prevBytesSent = 0;
    prevBytesReceived = 0;
    prevPacketsLost = 0;
    prevPacketsReceived = 0;
    start(pc, intervalMs, onStats) {
        this.stop();
        this.timer = setInterval(async () => {
            try {
                const report = await pc.getStats();
                const snapshot = this.extractSnapshot(report);
                onStats(snapshot);
            }
            catch {
                // Ignore transient getStats errors while peer connection is closing.
            }
        }, Math.max(500, intervalMs));
    }
    stop() {
        if (this.timer) {
            clearInterval(this.timer);
            this.timer = null;
        }
        this.prevTimestamp = 0;
        this.prevBytesSent = 0;
        this.prevBytesReceived = 0;
        this.prevPacketsLost = 0;
        this.prevPacketsReceived = 0;
    }
    extractSnapshot(report) {
        const now = Date.now();
        let rttMs = 0;
        let jitterMs = 0;
        let bytesSent = 0;
        let bytesReceived = 0;
        let packetsLost = 0;
        let packetsReceived = 0;
        let fps = 0;
        let videoCodec = 'VP8';
        let audioCodec = 'Opus';
        const codecMap = new Map();
        report.forEach((stat) => {
            if (stat.type === 'codec' && stat.mimeType) {
                codecMap.set(stat.id, String(stat.mimeType));
            }
        });
        report.forEach((stat) => {
            if (stat.type === 'candidate-pair' && stat.state === 'succeeded' && stat.nominated) {
                if (typeof stat.currentRoundTripTime === 'number') {
                    rttMs = Math.round(stat.currentRoundTripTime * 1000);
                }
            }
            else if (stat.type === 'outbound-rtp') {
                bytesSent += Number(stat.bytesSent || 0);
                if (stat.kind === 'video' && typeof stat.framesPerSecond === 'number') {
                    fps = Math.round(stat.framesPerSecond);
                }
                const mime = codecMap.get(stat.codecId);
                if (mime) {
                    if (stat.kind === 'video')
                        videoCodec = mime.replace(/^video\//i, '');
                    if (stat.kind === 'audio')
                        audioCodec = mime.replace(/^audio\//i, '');
                }
            }
            else if (stat.type === 'inbound-rtp') {
                bytesReceived += Number(stat.bytesReceived || 0);
                packetsLost += Math.max(0, Number(stat.packetsLost || 0));
                packetsReceived += Math.max(0, Number(stat.packetsReceived || 0));
                if (typeof stat.jitter === 'number') {
                    jitterMs = Math.max(jitterMs, Math.round(stat.jitter * 1000 * 10) / 10);
                }
            }
        });
        let outboundBitrateKbps = 0;
        let inboundBitrateKbps = 0;
        let lossRatio = 0;
        if (this.prevTimestamp > 0 && now > this.prevTimestamp) {
            const dtSec = (now - this.prevTimestamp) / 1000;
            outboundBitrateKbps = Math.max(0, Math.round(((bytesSent - this.prevBytesSent) * 8) / dtSec / 1000));
            inboundBitrateKbps = Math.max(0, Math.round(((bytesReceived - this.prevBytesReceived) * 8) / dtSec / 1000));
            const dLost = Math.max(0, packetsLost - this.prevPacketsLost);
            const dRecv = Math.max(0, packetsReceived - this.prevPacketsReceived);
            const total = dLost + dRecv;
            if (total > 0) {
                lossRatio = dLost / total;
            }
        }
        this.prevTimestamp = now;
        this.prevBytesSent = bytesSent;
        this.prevBytesReceived = bytesReceived;
        this.prevPacketsLost = packetsLost;
        this.prevPacketsReceived = packetsReceived;
        const mos = computeMosScore(rttMs, jitterMs, lossRatio);
        return {
            rttMs,
            jitterMs,
            packetLossPercent: Math.round(lossRatio * 1000) / 10,
            outboundBitrateKbps,
            inboundBitrateKbps,
            fps,
            videoCodec,
            audioCodec,
            mos,
            quality: classifyQuality(mos, lossRatio),
            timestamp: now,
        };
    }
}
exports.RtcQualityMonitor = RtcQualityMonitor;
//# sourceMappingURL=stats.js.map