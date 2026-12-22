export interface OpusSdpOptions {
    fec?: boolean;
    dtx?: boolean;
    stereo?: boolean;
    maxAverageBitrate?: number;
    minPtimeMs?: number;
}
export declare function optimizeOpusSdp(sdp: string, options?: OpusSdpOptions): string;
export declare function buildSimulcastEncodings(enabled: boolean): RTCRtpEncodingParameters[];
//# sourceMappingURL=sdp.d.ts.map