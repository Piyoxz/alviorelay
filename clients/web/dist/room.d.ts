import { WhiteboardOp } from './whiteboard.js';
import { AlvioRoomOptions, ConnectionState, DataMessageOptions, EventHandler, PeerInfo, PeerRole, PublishTrackOptions, RecordingStartOptions, StreamKind, StreamLayer, SubscribeOptions, TrackInfo } from './types.js';
export declare class AlvioRoom {
    private signaling;
    private options;
    private pc;
    private statsMonitor;
    private state;
    private selfPeerId;
    private roomId;
    private peers;
    private tracks;
    private localTracks;
    private localSenders;
    private listeners;
    private e2ee;
    private lastPeerName;
    private lastMetadata?;
    constructor(options?: AlvioRoomOptions);
    getState(): ConnectionState;
    getSelfPeerId(): string | null;
    getRoomId(): string | null;
    getPeers(): PeerInfo[];
    getTracks(): TrackInfo[];
    getPeerConnection(): RTCPeerConnection | null;
    on(event: string, handler: EventHandler): void;
    off(event: string, handler: EventHandler): void;
    private emit;
    private setState;
    private ensurePeerConnection;
    private negotiateOffer;
    private setupSignalingListeners;
    connect(url: string, token?: string): Promise<void>;
    join(roomId: string, peerName: string, metadata?: string): Promise<void>;
    switchRoom(targetRoomId: string): Promise<void>;
    kickPeer(targetPeerId: string, reason?: string): void;
    mutePeer(targetPeerId: string, kind?: StreamKind): void;
    setRoomLock(locked: boolean): void;
    setLobbyEnabled(enabled: boolean): void;
    approveWaitingPeer(targetPeerId: string): void;
    rejectWaitingPeer(targetPeerId: string, reason?: string): void;
    updatePeerRole(targetPeerId: string, role: PeerRole): void;
    createBreakoutRooms(names: string[]): void;
    assignBreakoutPeer(targetPeerId: string, breakoutRoomId: string): void;
    broadcastToBreakouts(message: string): void;
    closeBreakoutRooms(): void;
    enableE2ee(passphrase: string): Promise<string>;
    sendEncryptedChat(plaintext: string, destinationPeerIds?: string[]): Promise<void>;
    announceE2eeKey(keyId: string, publicKeyB64: string): void;
    sendWhiteboardOp(op: Pick<WhiteboardOp, 'id' | 'kind' | 'payload'>): void;
    requestWhiteboardSync(): void;
    publishTrack(track: MediaStreamTrack, options?: PublishTrackOptions): Promise<void>;
    /**
     * Swaps an active outbound track in-place without SDP renegotiation (ideal for live
     * Virtual Background / AR or RNNoise Audio Studio toggling).
     */
    replaceLocalTrack(source: string, nextTrack: MediaStreamTrack): Promise<boolean>;
    unpublishTrack(trackId: string): Promise<void>;
    subscribe(trackId: string, options?: SubscribeOptions): Promise<void>;
    setPreferredLayer(trackId: string, layer: StreamLayer): Promise<void>;
    sendData(payload: string, options?: DataMessageOptions): Promise<void>;
    sendCaption(text: string, options?: {
        language?: string;
        isFinal?: boolean;
    }): void;
    startRecording(apiBaseUrl: string, options?: RecordingStartOptions): Promise<any>;
    stopRecording(apiBaseUrl: string, sessionId: string): Promise<any>;
    private closePeerConnection;
    leave(): Promise<void>;
    disconnect(): void;
}
//# sourceMappingURL=room.d.ts.map