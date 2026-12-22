import { SignalingClient } from './signaling.js';
import { buildSimulcastEncodings, optimizeOpusSdp } from './sdp.js';
import { RtcQualityMonitor } from './stats.js';
import { AlvioE2eeManager } from './e2ee.js';
import { WhiteboardOp } from './whiteboard.js';
import {
  AlvioRoomOptions,
  ConnectionState,
  DataMessageOptions,
  EventHandler,
  PeerInfo,
  PeerRole,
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
  private subscribedTransceivers: Map<string, RTCRtpTransceiver> = new Map();
  private pendingRemoteCandidates: RTCIceCandidateInit[] = [];
  private offerChain: Promise<void> = Promise.resolve();
  private listeners: Map<string, Set<EventHandler>> = new Map();
  private e2ee: AlvioE2eeManager = new AlvioE2eeManager();
  private lastPeerName = 'Participant';
  private lastMetadata?: string;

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

    const baseConfig: RTCConfiguration = {
      iceServers: this.options.iceServers ?? [{ urls: 'stun:stun.l.google.com:19302' }],
    };
    let pc: RTCPeerConnection;
    try {
      pc = new RTCPeerConnection({
        ...baseConfig,
        encodedInsertableStreams: true,
      } as RTCConfiguration);
    } catch {
      pc = new RTCPeerConnection(baseConfig);
    }

    pc.onicecandidate = (event) => {
      if (event.candidate) {
        try {
          this.signaling.send('candidate', {
            candidate: event.candidate.candidate,
            sdp_mid: event.candidate.sdpMid ?? undefined,
            sdp_mline_index: event.candidate.sdpMLineIndex ?? undefined,
          });
        } catch {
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

  private async drainPendingCandidates(pc: RTCPeerConnection): Promise<void> {
    if (!pc.remoteDescription || this.pendingRemoteCandidates.length === 0) return;
    const queued = this.pendingRemoteCandidates.splice(0, this.pendingRemoteCandidates.length);
    for (const candidate of queued) {
      try {
        await pc.addIceCandidate(candidate);
      } catch (err) {
        this.emit('error', { code: 'ICE_CANDIDATE_ERROR', message: String(err) });
      }
    }
  }

  private negotiateOffer(offerOptions?: RTCOfferOptions): Promise<void> {
    const run = async () => {
      const pc = this.ensurePeerConnection();
      if (!pc) return;
      const offer = await pc.createOffer(offerOptions);
      const tunedSdp = optimizeOpusSdp(offer.sdp ?? '', {
        fec: this.options.opusFec ?? true,
        dtx: this.options.opusDtx ?? true,
      });
      await pc.setLocalDescription({ type: 'offer', sdp: tunedSdp });
      this.signaling.send('offer', { sdp: tunedSdp });
    };
    const next = this.offerChain.then(run, run);
    this.offerChain = next.catch(() => {});
    return next;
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
      if (this.localSenders.size > 0) {
        void this.negotiateOffer().catch(() => {});
      }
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
        await this.drainPendingCandidates(pc);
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
        await this.drainPendingCandidates(pc);
      } catch (err) {
        this.emit('error', { code: 'SDP_REMOTE_ANSWER_ERROR', message: String(err) });
      }
    });

    this.signaling.on('remote_candidate', async (payload: any) => {
      if (!payload?.candidate) return;
      const candidateInit: RTCIceCandidateInit = {
        candidate: payload.candidate,
        sdpMid: payload.sdp_mid ?? null,
        sdpMLineIndex: payload.sdp_mline_index ?? null,
      };
      const pc = this.pc;
      if (!pc || !pc.remoteDescription) {
        if (this.pendingRemoteCandidates.length < 128) {
          this.pendingRemoteCandidates.push(candidateInit);
        }
        return;
      }
      try {
        await pc.addIceCandidate(candidateInit);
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

    this.signaling.on('peer_kicked', (payload: any) => {
      this.closePeerConnection();
      this.e2ee.clear();
      this.roomId = null;
      this.peers.clear();
      this.tracks.clear();
      this.setState('connected');
      this.emit('peerKicked', payload);
    });

    this.signaling.on('mute_requested', (payload: any) => {
      this.emit('muteRequested', payload);
    });

    this.signaling.on('room_state_updated', (payload: any) => {
      this.emit('roomStateUpdated', payload);
    });

    this.signaling.on('waiting_in_lobby', (payload: any) => {
      this.emit('waitingInLobby', payload);
    });

    this.signaling.on('lobby_peer_waiting', (payload: any) => {
      this.emit('lobbyPeerWaiting', payload);
    });

    this.signaling.on('lobby_rejected', (payload: any) => {
      this.emit('lobbyRejected', payload);
    });

    this.signaling.on('peer_role_updated', (payload: any) => {
      if (payload?.peer_id && this.peers.has(payload.peer_id)) {
        const p = this.peers.get(payload.peer_id)!;
        p.role = payload.role;
      }
      this.emit('peerRoleUpdated', payload);
    });

    this.signaling.on('breakout_rooms_updated', (payload: any) => {
      this.emit('breakoutRoomsUpdated', payload);
    });

    this.signaling.on('move_to_room', (payload: any) => {
      this.emit('moveToRoom', payload);
    });

    this.signaling.on('breakout_announcement', (payload: any) => {
      this.emit('breakoutAnnouncement', payload);
    });

    this.signaling.on('encrypted_message_received', async (payload: any) => {
      if (this.e2ee.isEnabled()) {
        try {
          const plaintext = await this.e2ee.decryptText({
            keyId: payload.key_id,
            ivB64: payload.iv_b64,
            ciphertextB64: payload.ciphertext_b64,
          });
          this.emit('encryptedMessageReceived', { ...payload, plaintext, decrypted: true });
          return;
        } catch {
        }
      }
      this.emit('encryptedMessageReceived', { ...payload, decrypted: false });
    });

    this.signaling.on('e2ee_key_announced', (payload: any) => {
      this.emit('e2eeKeyAnnounced', payload);
    });

    this.signaling.on('whiteboard_event', (payload: any) => {
      this.emit('whiteboardEvent', payload?.op);
    });

    this.signaling.on('whiteboard_snapshot', (payload: any) => {
      this.emit('whiteboardSnapshot', payload?.ops || []);
    });

    this.signaling.on('poll_created', (payload: any) => {
      this.emit('pollCreated', payload?.poll);
    });

    this.signaling.on('poll_updated', (payload: any) => {
      this.emit('pollUpdated', payload?.poll);
    });

    this.signaling.on('poll_closed', (payload: any) => {
      this.emit('pollClosed', payload);
    });

    this.signaling.on('polls_snapshot', (payload: any) => {
      this.emit('pollsSnapshot', payload?.polls || []);
    });

    this.signaling.on('spotlight_updated', (payload: any) => {
      this.emit('spotlightUpdated', payload);
    });

    this.signaling.on('pinned_message_updated', (payload: any) => {
      this.emit('pinnedMessageUpdated', payload?.message ?? null);
    });

    this.signaling.on('lobby_message_received', (payload: any) => {
      this.emit('lobbyMessageReceived', payload);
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
    this.lastPeerName = peerName;
    this.lastMetadata = metadata;
    this.signaling.send('join', {
      room_id: roomId,
      peer_name: peerName,
      metadata,
    });
  }

  public async switchRoom(targetRoomId: string): Promise<void> {
    this.closePeerConnection();
    this.e2ee.clear();
    this.peers.clear();
    this.tracks.clear();
    this.roomId = null;
    await this.join(targetRoomId, this.lastPeerName, this.lastMetadata);
  }

  public kickPeer(targetPeerId: string, reason?: string): void {
    this.signaling.send('kick_peer', { target_peer_id: targetPeerId, reason });
  }

  public mutePeer(targetPeerId: string, kind: StreamKind = 'audio'): void {
    this.signaling.send('mute_peer', { target_peer_id: targetPeerId, kind });
  }

  public setRoomLock(locked: boolean): void {
    this.signaling.send('set_room_lock', { locked });
  }

  public setLobbyEnabled(enabled: boolean): void {
    this.signaling.send('set_lobby_enabled', { enabled });
  }

  public approveWaitingPeer(targetPeerId: string): void {
    this.signaling.send('approve_waiting_peer', { target_peer_id: targetPeerId });
  }

  public rejectWaitingPeer(targetPeerId: string, reason?: string): void {
    this.signaling.send('reject_waiting_peer', { target_peer_id: targetPeerId, reason });
  }

  public updatePeerRole(targetPeerId: string, role: PeerRole): void {
    this.signaling.send('update_peer_role', { target_peer_id: targetPeerId, role });
  }

  public createBreakoutRooms(names: string[]): void {
    this.signaling.send('create_breakout_rooms', { names });
  }

  public assignBreakoutPeer(targetPeerId: string, breakoutRoomId: string): void {
    this.signaling.send('assign_breakout_peer', {
      target_peer_id: targetPeerId,
      breakout_room_id: breakoutRoomId,
    });
  }

  public broadcastToBreakouts(message: string): void {
    this.signaling.send('broadcast_to_breakouts', { message });
  }

  public closeBreakoutRooms(): void {
    this.signaling.send('close_breakout_rooms');
  }

  public async enableE2ee(passphrase: string): Promise<string> {
    const scope = this.roomId || 'default-room';
    const keyId = await this.e2ee.setRoomPassphrase(scope, passphrase);
    this.e2ee.attachToPeerConnection(this.pc);
    return keyId;
  }

  public async sendEncryptedChat(
    plaintext: string,
    destinationPeerIds: string[] = [],
  ): Promise<void> {
    const enc = await this.e2ee.encryptText(plaintext);
    this.signaling.send('encrypted_message', {
      destination_peer_ids: destinationPeerIds,
      key_id: enc.keyId,
      iv_b64: enc.ivB64,
      ciphertext_b64: enc.ciphertextB64,
      sender_pub_key_b64: enc.senderPubKeyB64,
    });
  }

  public announceE2eeKey(keyId: string, publicKeyB64: string): void {
    this.signaling.send('e2ee_key_announce', {
      key_id: keyId,
      public_key_b64: publicKeyB64,
    });
  }

  public sendWhiteboardOp(op: Pick<WhiteboardOp, 'id' | 'kind' | 'payload'>): void {
    this.signaling.send('whiteboard_update', {
      op_id: op.id,
      kind: op.kind,
      payload: op.payload,
    });
  }

  public requestWhiteboardSync(): void {
    this.signaling.send('whiteboard_sync_request');
  }

  public createPoll(question: string, options: string[]): void {
    this.signaling.send('create_poll', { question, options });
  }

  public votePoll(pollId: string, optionIndex: number): void {
    this.signaling.send('vote_poll', { poll_id: pollId, option_index: optionIndex });
  }

  public closePoll(pollId: string): void {
    this.signaling.send('close_poll', { poll_id: pollId });
  }

  public requestPollsSync(): void {
    this.signaling.send('polls_sync_request');
  }

  public setSpotlight(peerId: string | null): void {
    this.signaling.send('set_spotlight', { peer_id: peerId });
  }

  public pinMessage(text: string): void {
    this.signaling.send('pin_message', { text });
  }

  public unpinMessage(): void {
    this.signaling.send('unpin_message');
  }

  public sendLobbyMessage(text: string, targetPeerId?: string): void {
    this.signaling.send('send_lobby_message', {
      target_peer_id: targetPeerId ?? null,
      text,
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

  public async replaceLocalTrack(source: string, nextTrack: MediaStreamTrack): Promise<boolean> {
    const sender = this.localSenders.get(source);
    if (!sender) return false;
    await sender.replaceTrack(nextTrack);
    this.localTracks.set(source, nextTrack);
    return true;
  }

  public async unpublishTrack(trackId: string): Promise<void> {
    let matchedKey: string | null = null;
    if (this.localSenders.has(trackId) || this.localTracks.has(trackId)) {
      matchedKey = trackId;
    } else {
      for (const [source, track] of this.localTracks.entries()) {
        if (track.id === trackId) {
          matchedKey = source;
          break;
        }
      }
    }
    if (matchedKey) {
      const sender = this.localSenders.get(matchedKey);
      if (sender && this.pc && typeof this.pc.removeTrack === 'function') {
        try {
          this.pc.removeTrack(sender);
        } catch {
        }
      }
      this.localSenders.delete(matchedKey);
      this.localTracks.delete(matchedKey);
      if (this.state === 'in_room') {
        await this.negotiateOffer().catch(() => {});
      }
    }
    this.signaling.send('unpublish_track', {
      track_id: trackId,
    });
  }

  public async subscribe(trackId: string, options?: SubscribeOptions): Promise<void> {
    const info = this.tracks.get(trackId);
    const pc = this.ensurePeerConnection();
    if (
      pc &&
      typeof pc.addTransceiver === 'function' &&
      !this.subscribedTransceivers.has(trackId)
    ) {
      const kind =
        info?.kind === 'audio' || info?.kind === 'screen_audio' ? 'audio' : 'video';
      const transceiver = pc.addTransceiver(kind, { direction: 'recvonly' });
      this.subscribedTransceivers.set(trackId, transceiver);
      if (this.state === 'in_room') {
        await this.negotiateOffer().catch(() => {});
      }
    }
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
    const headers: Record<string, string> = { 'Content-Type': 'application/json' };
    if (options?.authToken) {
      headers['Authorization'] = `Bearer ${options.authToken}`;
    }
    const resp = await fetch(`${base}/api/egress/start`, {
      method: 'POST',
      headers,
      body: JSON.stringify({
        room_id: this.roomId,
        format: options?.format ?? 'webm',
        engine: options?.engine,
        layout: options?.layout,
        grid_slots: options?.gridSlots,
        width: options?.width,
        height: options?.height,
        rtmp_url: options?.rtmpUrl,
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

  public async stopRecording(
    apiBaseUrl: string,
    sessionId: string,
    authToken?: string,
  ): Promise<any> {
    const base = apiBaseUrl.replace(/\/$/, '');
    const headers: Record<string, string> = { 'Content-Type': 'application/json' };
    if (authToken) {
      headers['Authorization'] = `Bearer ${authToken}`;
    }
    const resp = await fetch(`${base}/api/egress/stop`, {
      method: 'POST',
      headers,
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
    this.subscribedTransceivers.clear();
    this.pendingRemoteCandidates = [];
  }

  public async leave(): Promise<void> {
    this.signaling.send('leave');
    this.closePeerConnection();
    this.e2ee.clear();
    this.roomId = null;
    this.peers.clear();
    this.tracks.clear();
    this.setState('connected');
    this.emit('roomLeft');
  }

  public disconnect(): void {
    this.closePeerConnection();
    this.e2ee.clear();
    this.signaling.close();
    this.roomId = null;
    this.selfPeerId = null;
    this.peers.clear();
    this.tracks.clear();
    this.setState('disconnected');
    this.emit('disconnected');
  }
}
