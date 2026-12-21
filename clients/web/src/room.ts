import { SignalingClient } from './signaling.js';
import { buildSimulcastEncodings, optimizeOpusSdp } from './sdp.js';
import { RtcQualityMonitor } from './stats.js';
import {
  AlvioRoomOptions,
  ConnectionState,
  DataMessageOptions,
  EventHandler,
  PeerInfo,
  PublishTrackOptions,
  RecordingStartOptions,
  StreamKind,
  StreamLayer,
  SubscribeOptions,
  TrackInfo,
} from './types.js';

export class AlvioRoom {
  private signaling: SignalingClient;
  private options: AlvioRoomOptions;
  private pc: RTCPeerConnection | null = null;
  private statsMonitor: RtcQualityMonitor = new RtcQualityMonitor();
  private state: ConnectionState = 'disconnected';
  private selfPeerId: string | null = null;
  private roomId: string | null = null;
  private peers: Map<string, PeerInfo> = new Map();
  private tracks: Map<string, TrackInfo> = new Map();
  private localTracks: Map<string, MediaStreamTrack> = new Map();
  private localSenders: Map<string, RTCRtpSender> = new Map();
  private listeners: Map<string, Set<EventHandler>> = new Map();

  constructor(options: AlvioRoomOptions = {}) {
    this.options = options;
    this.signaling = new SignalingClient();
    this.setupSignalingListeners();
  }

  public getState(): ConnectionState {
    return this.state;
  }

  public getSelfPeerId(): string | null {
    return this.selfPeerId;
  }

  public getRoomId(): string | null {
    return this.roomId;
  }

  public getPeers(): PeerInfo[] {
    return Array.from(this.peers.values());
  }

  public getTracks(): TrackInfo[] {
    return Array.from(this.tracks.values());
  }

  public getPeerConnection(): RTCPeerConnection | null {
    return this.pc;
  }

  public on(event: string, handler: EventHandler): void {
    if (!this.listeners.has(event)) {
      this.listeners.set(event, new Set());
    }
    this.listeners.get(event)!.add(handler);
  }

  public off(event: string, handler: EventHandler): void {
    const set = this.listeners.get(event);
    if (set) {
      set.delete(handler);
    }
  }

  private emit(event: string, data?: any): void {
    const handlers = this.listeners.get(event);
    if (handlers) {
      for (const h of handlers) {
        try {
          h(data);
        } catch (err) {
          console.error(`[AlvioRoom] Event error '${event}':`, err);
        }
      }
    }
  }

  private setState(newState: ConnectionState): void {
    this.state = newState;
    this.emit('stateChanged', newState);
  }

  private ensurePeerConnection(): RTCPeerConnection | null {
    if (this.pc) return this.pc;
    if (typeof RTCPeerConnection === 'undefined') {
      return null;
    }

    const pc = new RTCPeerConnection({
      iceServers: this.options.iceServers ?? [{ urls: 'stun:stun.l.google.com:19302' }],
    });

    pc.onicecandidate = (event) => {
      if (event.candidate) {
        try {
          this.signaling.send('candidate', {
            candidate: event.candidate.candidate,
            sdp_mid: event.candidate.sdpMid ?? undefined,
            sdp_mline_index: event.candidate.sdpMLineIndex ?? undefined,
          });
        } catch {
          // Signaling socket may already be closed.
        }
      }
    };

    pc.ontrack = (event) => {
      this.emit('trackSubscribed', {
        track: event.track,
        streams: event.streams,
      });
    };

    pc.onconnectionstatechange = () => {
      if (pc.connectionState === 'failed' && (this.options.autoIceRestart ?? true)) {
        this.emit('iceRestarting');
        void this.negotiateOffer({ iceRestart: true });
      }
    };

    this.pc = pc;
    this.statsMonitor.start(pc, this.options.statsIntervalMs ?? 2000, (stats) => {
      this.emit('stats', stats);
    });
    return pc;
  }

  private async negotiateOffer(offerOptions?: RTCOfferOptions): Promise<void> {
    const pc = this.ensurePeerConnection();
    if (!pc) return;
    const offer = await pc.createOffer(offerOptions);
    const tunedSdp = optimizeOpusSdp(offer.sdp ?? '', {
      fec: this.options.opusFec ?? true,
      dtx: this.options.opusDtx ?? true,
    });
    await pc.setLocalDescription({ type: 'offer', sdp: tunedSdp });
    this.signaling.send('offer', { sdp: tunedSdp });
  }

  private setupSignalingListeners(): void {
    this.signaling.on('ack', (payload: any) => {
      this.selfPeerId = payload.peer_id;
      this.setState('connected');
      this.emit('connected', { peerId: payload.peer_id, nodeId: payload.node_id });
    });

    this.signaling.on('room_joined', (payload: any) => {
      this.roomId = payload.room_id;
      this.selfPeerId = payload.self_peer_id;
      this.peers.clear();
      for (const p of payload.peers || []) {
        this.peers.set(p.id, p);
      }
      this.tracks.clear();
      for (const t of payload.active_tracks || []) {
        this.tracks.set(t.id, t);
      }
      this.ensurePeerConnection();
      this.setState('in_room');
      this.emit('roomJoined', {
        roomId: payload.room_id,
        peers: this.getPeers(),
        tracks: this.getTracks(),
      });
    });

    this.signaling.on('remote_offer', async (payload: any) => {
      const pc = this.ensurePeerConnection();
      if (!pc || !payload?.sdp) return;
      try {
        await pc.setRemoteDescription({ type: 'offer', sdp: payload.sdp });
        const answer = await pc.createAnswer();
        const tunedSdp = optimizeOpusSdp(answer.sdp ?? '', {
          fec: this.options.opusFec ?? true,
          dtx: this.options.opusDtx ?? true,
        });
        await pc.setLocalDescription({ type: 'answer', sdp: tunedSdp });
        this.signaling.send('answer', { sdp: tunedSdp });
      } catch (err) {
        this.emit('error', { code: 'SDP_ANSWER_ERROR', message: String(err) });
      }
    });

    this.signaling.on('remote_answer', async (payload: any) => {
      const pc = this.pc;
      if (!pc || !payload?.sdp) return;
      try {
        await pc.setRemoteDescription({ type: 'answer', sdp: payload.sdp });
      } catch (err) {
        this.emit('error', { code: 'SDP_REMOTE_ANSWER_ERROR', message: String(err) });
      }
    });

    this.signaling.on('remote_candidate', async (payload: any) => {
      const pc = this.pc;
      if (!pc || !payload?.candidate) return;
      try {
        await pc.addIceCandidate({
          candidate: payload.candidate,
          sdpMid: payload.sdp_mid ?? null,
          sdpMLineIndex: payload.sdp_mline_index ?? null,
        });
      } catch (err) {
        this.emit('error', { code: 'ICE_CANDIDATE_ERROR', message: String(err) });
      }
    });

    this.signaling.on('peer_joined', (payload: any) => {
      const peer = payload.peer;
      if (peer) {
        this.peers.set(peer.id, peer);
        this.emit('peerJoined', peer);
      }
    });

    this.signaling.on('peer_left', (payload: any) => {
      if (payload.peer_id) {
        this.peers.delete(payload.peer_id);
        this.emit('peerLeft', { peerId: payload.peer_id, reason: payload.reason });
      }
    });

    this.signaling.on('track_published', (payload: any) => {
      const track = payload.track;
      if (track) {
        this.tracks.set(track.id, track);
        this.emit('trackPublished', track);
      }
    });

    this.signaling.on('track_unpublished', (payload: any) => {
      if (payload.track_id) {
        this.tracks.delete(payload.track_id);
        this.emit('trackUnpublished', payload.track_id);
      }
    });

    this.signaling.on('data_received', (payload: any) => {
      this.emit('dataReceived', {
        sourcePeerId: payload.source_peer_id,
        payload: payload.payload,
      });
    });

    this.signaling.on('active_speakers_changed', (payload: any) => {
      this.emit('activeSpeakersChanged', payload?.speakers || []);
    });

    this.signaling.on('caption_received', (payload: any) => {
      this.emit('captionReceived', payload);
    });

    this.signaling.on('error', (payload: any) => {
      this.emit('error', payload);
    });

    this.signaling.on('close', () => {
      this.setState('disconnected');
      this.emit('disconnected');
    });

    this.signaling.on('reconnecting', (data: any) => {
      this.setState('reconnecting');
      this.emit('reconnecting', data);
    });
  }

  public async connect(url: string, token?: string): Promise<void> {
    this.setState('connecting');
    await this.signaling.connect(url, token);
  }

  public async join(roomId: string, peerName: string, metadata?: string): Promise<void> {
    this.signaling.send('join', {
      room_id: roomId,
      peer_name: peerName,
      metadata,
    });
  }

  public async publishTrack(
    track: MediaStreamTrack,
    options?: PublishTrackOptions,
  ): Promise<void> {
    const kind: StreamKind = track.kind === 'video' ? 'video' : 'audio';
    const source = options?.source || (kind === 'video' ? 'camera' : 'microphone');
    const useSimulcast = kind === 'video' && Boolean(options?.simulcast);
    const layers: StreamLayer[] =
      options?.layers || (useSimulcast ? ['low', 'medium', 'high'] : ['high']);

    this.localTracks.set(source, track);

    const pc = this.ensurePeerConnection();
    if (pc && typeof pc.addTransceiver === 'function') {
      const transceiver = pc.addTransceiver(track, {
        direction: 'sendonly',
        sendEncodings: kind === 'video' ? buildSimulcastEncodings(useSimulcast) : undefined,
      });
      if (kind === 'video' && typeof transceiver.sender.getParameters === 'function') {
        const params = transceiver.sender.getParameters();
        (params as any).degradationPreference = 'maintain-framerate';
        transceiver.sender.setParameters(params).catch(() => {});
      }
      this.localSenders.set(source, transceiver.sender);
      if (this.state === 'in_room') {
        await this.negotiateOffer().catch(() => {});
      }
    }

    this.signaling.send('publish_track', {
      kind,
      source,
      layers,
    });
  }

  /**
   * Swaps an active outbound track in-place without SDP renegotiation (ideal for live
   * Virtual Background / AR or RNNoise Audio Studio toggling).
   */
  public async replaceLocalTrack(source: string, nextTrack: MediaStreamTrack): Promise<boolean> {
    const sender = this.localSenders.get(source);
    if (!sender) return false;
    await sender.replaceTrack(nextTrack);
    this.localTracks.set(source, nextTrack);
    return true;
  }

  public async unpublishTrack(trackId: string): Promise<void> {
    this.signaling.send('unpublish_track', {
      track_id: trackId,
    });
    this.localTracks.delete(trackId);
  }

  public async subscribe(trackId: string, options?: SubscribeOptions): Promise<void> {
    this.signaling.send('subscribe', {
      track_id: trackId,
      preferred_layer: options?.preferredLayer,
    });
  }

  public async setPreferredLayer(trackId: string, layer: StreamLayer): Promise<void> {
    this.signaling.send('layer_select', {
      track_id: trackId,
      layer,
    });
  }

  public async sendData(payload: string, options?: DataMessageOptions): Promise<void> {
    this.signaling.send('data_message', {
      destination_peer_ids: options?.destinationPeerIds || [],
      payload,
      reliable: options?.reliable ?? true,
    });
  }

  public sendCaption(text: string, options?: { language?: string; isFinal?: boolean }): void {
    const trimmed = text.trim();
    if (!trimmed) return;
    this.signaling.send('caption', {
      text: trimmed.slice(0, 500),
      language: options?.language ?? 'id-ID',
      is_final: options?.isFinal ?? true,
    });
  }

  public async startRecording(
    apiBaseUrl: string,
    options?: RecordingStartOptions,
  ): Promise<any> {
    if (!this.roomId) {
      throw new Error('Cannot start recording before joining a room');
    }
    const base = apiBaseUrl.replace(/\/$/, '');
    const resp = await fetch(`${base}/api/egress/start`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        room_id: this.roomId,
        format: options?.format ?? 'mp4',
        destination_path: options?.destinationPath,
        record_audio: options?.recordAudio ?? true,
        record_video: options?.recordVideo ?? true,
      }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data?.error || `Failed to start recording (HTTP ${resp.status})`);
    }
    return data;
  }

  public async stopRecording(apiBaseUrl: string, sessionId: string): Promise<any> {
    const base = apiBaseUrl.replace(/\/$/, '');
    const resp = await fetch(`${base}/api/egress/stop`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sessionId }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data?.error || `Failed to stop recording (HTTP ${resp.status})`);
    }
    return data;
  }

  private closePeerConnection(): void {
    this.statsMonitor.stop();
    if (this.pc) {
      this.pc.close();
      this.pc = null;
    }
    this.localSenders.clear();
  }

  public async leave(): Promise<void> {
    this.signaling.send('leave');
    this.closePeerConnection();
    this.roomId = null;
    this.peers.clear();
    this.tracks.clear();
    this.setState('connected');
    this.emit('roomLeft');
  }

  public disconnect(): void {
    this.closePeerConnection();
    this.signaling.close();
    this.roomId = null;
    this.selfPeerId = null;
    this.peers.clear();
    this.tracks.clear();
    this.setState('disconnected');
    this.emit('disconnected');
  }
}
