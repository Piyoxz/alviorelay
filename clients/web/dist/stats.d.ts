export type ConnectionQualityGrade = 'excellent' | 'good' | 'fair' | 'poor';
export interface RtcQualityStats {
    rttMs: number;
    jitterMs: number;
    packetLossPercent: number;
    outboundBitrateKbps: number;
    inboundBitrateKbps: number;
    fps: number;
    videoCodec: string;
    audioCodec: string;
    mos: number;
    quality: ConnectionQualityGrade;
    timestamp: number;
}
/**
 * Computes an estimated Mean Opinion Score (1.0 - 4.5) using a simplified ITU-T G.107 E-Model.
 */
export declare function computeMosScore(rttMs: number, jitterMs: number, lossRatio: number): number;
export declare function classifyQuality(mos: number, lossRatio: number): ConnectionQualityGrade;
export declare class RtcQualityMonitor {
    private timer;
    private prevTimestamp;
    private prevBytesSent;
    private prevBytesReceived;
    private prevPacketsLost;
    private prevPacketsReceived;
    start(pc: RTCPeerConnection, intervalMs: number, onStats: (stats: RtcQualityStats) => void): void;
    stop(): void;
    private extractSnapshot;
}
//# sourceMappingURL=stats.d.ts.map