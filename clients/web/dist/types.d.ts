export type StreamKind = 'audio' | 'video' | 'screen' | 'screen_audio';
export type StreamLayer = 'low' | 'medium' | 'high';
export type ConnectionState = 'disconnected' | 'connecting' | 'connected' | 'in_room' | 'reconnecting' | 'failed';
export type PeerRole = 'host' | 'moderator' | 'participant' | 'viewer';
export interface PeerInfo {
    id: string;
    name: string;
    metadata?: string;
    role?: PeerRole;
}
export interface BreakoutRoomInfo {
    room_id: string;
    name: string;
    parent_room_id: string;
    peer_count: number;
}
export interface TrackInfo {
    id: string;
    peer_id: string;
    kind: StreamKind;
    source: string;
    layers: StreamLayer[];
}
export interface ActiveSpeakerInfo {
    peer_id: string;
    level_dbov: number;
    speaking: boolean;
}
export interface CaptionEvent {
    peer_id: string;
    peer_name: string;
    text: string;
    language: string;
    is_final: boolean;
    timestamp_ms: number;
}
export type EgressEngine = 'auto' | 'native_webm' | 'ffmpeg';
export type EgressLayout = 'single' | 'grid' | 'speaker';
export interface PollOptionInfo {
    index: number;
    label: string;
    votes: number;
}
export interface PollInfo {
    id: string;
    question: string;
    options: PollOptionInfo[];
    created_by_peer_id: string;
    created_by_name: string;
    closed: boolean;
    total_votes: number;
    created_at_ms: number;
}
export interface PinnedMessageInfo {
    text: string;
    pinned_by_peer_id: string;
    pinned_by_name: string;
    timestamp_ms: number;
}
export interface RecordingStartOptions {
    format?: 'mp4' | 'webm' | 'hls' | 'rtmp';
    engine?: EgressEngine;
    layout?: EgressLayout;
    gridSlots?: number;
    width?: number;
    height?: number;
    rtmpUrl?: string;
    authToken?: string;
    destinationPath?: string;
    recordAudio?: boolean;
    recordVideo?: boolean;
}
export interface SignalEnvelope {
    version: number;
    id: string;
    type: string;
    payload?: any;
}
export interface PublishTrackOptions {
    source?: string;
    simulcast?: boolean;
    layers?: StreamLayer[];
    opusFec?: boolean;
    opusDtx?: boolean;
}
export interface AlvioRoomOptions {
    iceServers?: RTCIceServer[];
    statsIntervalMs?: number;
    autoIceRestart?: boolean;
    opusFec?: boolean;
    opusDtx?: boolean;
}
export interface SubscribeOptions {
    preferredLayer?: StreamLayer;
}
export interface DataMessageOptions {
    destinationPeerIds?: string[];
    reliable?: boolean;
}
export type EventHandler<T = any> = (data: T) => void;
//# sourceMappingURL=types.d.ts.map