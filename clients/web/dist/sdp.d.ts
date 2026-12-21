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
export declare function optimizeOpusSdp(sdp: string, options?: OpusSdpOptions): string;
/**
 * Returns standard 3-tier simulcast encodings (`q`, `h`, `f`) or a single full-quality encoding.
 */
export declare function buildSimulcastEncodings(enabled: boolean): RTCRtpEncodingParameters[];
//# sourceMappingURL=sdp.d.ts.map