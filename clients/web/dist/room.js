"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.AlvioRoom = void 0;
const signaling_js_1 = require("./signaling.js");
const sdp_js_1 = require("./sdp.js");
const stats_js_1 = require("./stats.js");
const e2ee_js_1 = require("./e2ee.js");
class AlvioRoom {
    signaling;
    options;
    pc = null;
    statsMonitor = new stats_js_1.RtcQualityMonitor();
    state = 'disconnected';
    selfPeerId = null;
    roomId = null;
    peers = new Map();
    tracks = new Map();
    localTracks = new Map();
    localSenders = new Map();
    subscribedTransceivers = new Map();
    pendingRemoteCandidates = [];
    offerChain = Promise.resolve();
    listeners = new Map();
    e2ee = new e2ee_js_1.AlvioE2eeManager();
    lastPeerName = 'Participant';
    lastMetadata;
    constructor(options = {}) {
        this.options = options;
        this.signaling = new signaling_js_1.SignalingClient();
        this.setupSignalingListeners();
    }
    getState() {
        return this.state;
    }
    getSelfPeerId() {
        return this.selfPeerId;
    }
    getRoomId() {
        return this.roomId;
    }
    getPeers() {
        return Array.from(this.peers.values());
    }
    getTracks() {
        return Array.from(this.tracks.values());
    }
    getPeerConnection() {
        return this.pc;
    }
    on(event, handler) {
        if (!this.listeners.has(event)) {
            this.listeners.set(event, new Set());
        }
        this.listeners.get(event).add(handler);
    }
    off(event, handler) {
        const set = this.listeners.get(event);
        if (set) {
            set.delete(handler);
        }
    }
    emit(event, data) {
        const handlers = this.listeners.get(event);
        if (handlers) {
            for (const h of handlers) {
                try {
                    h(data);
                }
                catch (err) {
                    console.error(`[AlvioRoom] Event error '${event}':`, err);
                }
            }
        }
    }
    setState(newState) {
        this.state = newState;
        this.emit('stateChanged', newState);
    }
    ensurePeerConnection() {
        if (this.pc)
            return this.pc;
        if (typeof RTCPeerConnection === 'undefined') {
            return null;
        }
        const baseConfig = {
            iceServers: this.options.iceServers ?? [{ urls: 'stun:stun.l.google.com:19302' }],
        };
        let pc;
        try {
            pc = new RTCPeerConnection({
                ...baseConfig,
                encodedInsertableStreams: true,
            });
        }
        catch {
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
                }
                catch {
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
    async drainPendingCandidates(pc) {
        if (!pc.remoteDescription || this.pendingRemoteCandidates.length === 0)
            return;
        const queued = this.pendingRemoteCandidates.splice(0, this.pendingRemoteCandidates.length);
        for (const candidate of queued) {
            try {
                await pc.addIceCandidate(candidate);
            }
            catch (err) {
                this.emit('error', { code: 'ICE_CANDIDATE_ERROR', message: String(err) });
            }
        }
    }
    negotiateOffer(offerOptions) {
        const run = async () => {
            const pc = this.ensurePeerConnection();
            if (!pc)
                return;
            const offer = await pc.createOffer(offerOptions);
            const tunedSdp = (0, sdp_js_1.optimizeOpusSdp)(offer.sdp ?? '', {
                fec: this.options.opusFec ?? true,
                dtx: this.options.opusDtx ?? true,
            });
            await pc.setLocalDescription({ type: 'offer', sdp: tunedSdp });
            this.signaling.send('offer', { sdp: tunedSdp });
        };
        const next = this.offerChain.then(run, run);
        this.offerChain = next.catch(() => { });
        return next;
    }
    setupSignalingListeners() {
        this.signaling.on('ack', (payload) => {
            this.selfPeerId = payload.peer_id;
            this.setState('connected');
            this.emit('connected', { peerId: payload.peer_id, nodeId: payload.node_id });
        });
        this.signaling.on('room_joined', (payload) => {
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
                void this.negotiateOffer().catch(() => { });
            }
            this.emit('roomJoined', {
                roomId: payload.room_id,
                peers: this.getPeers(),
                tracks: this.getTracks(),
            });
        });
        this.signaling.on('remote_offer', async (payload) => {
            const pc = this.ensurePeerConnection();
            if (!pc || !payload?.sdp)
                return;
            try {
                await pc.setRemoteDescription({ type: 'offer', sdp: payload.sdp });
                await this.drainPendingCandidates(pc);
                const answer = await pc.createAnswer();
                const tunedSdp = (0, sdp_js_1.optimizeOpusSdp)(answer.sdp ?? '', {
                    fec: this.options.opusFec ?? true,
                    dtx: this.options.opusDtx ?? true,
                });
                await pc.setLocalDescription({ type: 'answer', sdp: tunedSdp });
                this.signaling.send('answer', { sdp: tunedSdp });
            }
            catch (err) {
                this.emit('error', { code: 'SDP_ANSWER_ERROR', message: String(err) });
            }
        });
        this.signaling.on('remote_answer', async (payload) => {
            const pc = this.pc;
            if (!pc || !payload?.sdp)
                return;
            try {
                await pc.setRemoteDescription({ type: 'answer', sdp: payload.sdp });
                await this.drainPendingCandidates(pc);
            }
            catch (err) {
                this.emit('error', { code: 'SDP_REMOTE_ANSWER_ERROR', message: String(err) });
            }
        });
        this.signaling.on('remote_candidate', async (payload) => {
            if (!payload?.candidate)
                return;
            const candidateInit = {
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
            }
            catch (err) {
                this.emit('error', { code: 'ICE_CANDIDATE_ERROR', message: String(err) });
            }
        });
        this.signaling.on('peer_joined', (payload) => {
            const peer = payload.peer;
            if (peer) {
                this.peers.set(peer.id, peer);
                this.emit('peerJoined', peer);
            }
        });
        this.signaling.on('peer_left', (payload) => {
            if (payload.peer_id) {
                this.peers.delete(payload.peer_id);
                this.emit('peerLeft', { peerId: payload.peer_id, reason: payload.reason });
            }
        });
        this.signaling.on('track_published', (payload) => {
            const track = payload.track;
            if (track) {
                this.tracks.set(track.id, track);
                this.emit('trackPublished', track);
            }
        });
        this.signaling.on('track_unpublished', (payload) => {
            if (payload.track_id) {
                this.tracks.delete(payload.track_id);
                this.emit('trackUnpublished', payload.track_id);
            }
        });
        this.signaling.on('data_received', (payload) => {
            this.emit('dataReceived', {
                sourcePeerId: payload.source_peer_id,
                payload: payload.payload,
            });
        });
        this.signaling.on('active_speakers_changed', (payload) => {
            this.emit('activeSpeakersChanged', payload?.speakers || []);
        });
        this.signaling.on('caption_received', (payload) => {
            this.emit('captionReceived', payload);
        });
        this.signaling.on('peer_kicked', (payload) => {
            this.closePeerConnection();
            this.e2ee.clear();
            this.roomId = null;
            this.peers.clear();
            this.tracks.clear();
            this.setState('connected');
            this.emit('peerKicked', payload);
        });
        this.signaling.on('mute_requested', (payload) => {
            this.emit('muteRequested', payload);
        });
        this.signaling.on('room_state_updated', (payload) => {
            this.emit('roomStateUpdated', payload);
        });
        this.signaling.on('waiting_in_lobby', (payload) => {
            this.emit('waitingInLobby', payload);
        });
        this.signaling.on('lobby_peer_waiting', (payload) => {
            this.emit('lobbyPeerWaiting', payload);
        });
        this.signaling.on('lobby_rejected', (payload) => {
            this.emit('lobbyRejected', payload);
        });
        this.signaling.on('peer_role_updated', (payload) => {
            if (payload?.peer_id && this.peers.has(payload.peer_id)) {
                const p = this.peers.get(payload.peer_id);
                p.role = payload.role;
            }
            this.emit('peerRoleUpdated', payload);
        });
        this.signaling.on('breakout_rooms_updated', (payload) => {
            this.emit('breakoutRoomsUpdated', payload);
        });
        this.signaling.on('move_to_room', (payload) => {
            this.emit('moveToRoom', payload);
        });
        this.signaling.on('breakout_announcement', (payload) => {
            this.emit('breakoutAnnouncement', payload);
        });
        this.signaling.on('encrypted_message_received', async (payload) => {
            if (this.e2ee.isEnabled()) {
                try {
                    const plaintext = await this.e2ee.decryptText({
                        keyId: payload.key_id,
                        ivB64: payload.iv_b64,
                        ciphertextB64: payload.ciphertext_b64,
                    });
                    this.emit('encryptedMessageReceived', { ...payload, plaintext, decrypted: true });
                    return;
                }
                catch {
                }
            }
            this.emit('encryptedMessageReceived', { ...payload, decrypted: false });
        });
        this.signaling.on('e2ee_key_announced', (payload) => {
            this.emit('e2eeKeyAnnounced', payload);
        });
        this.signaling.on('whiteboard_event', (payload) => {
            this.emit('whiteboardEvent', payload?.op);
        });
        this.signaling.on('whiteboard_snapshot', (payload) => {
            this.emit('whiteboardSnapshot', payload?.ops || []);
        });
        this.signaling.on('poll_created', (payload) => {
            this.emit('pollCreated', payload?.poll);
        });
        this.signaling.on('poll_updated', (payload) => {
            this.emit('pollUpdated', payload?.poll);
        });
        this.signaling.on('poll_closed', (payload) => {
            this.emit('pollClosed', payload);
        });
        this.signaling.on('polls_snapshot', (payload) => {
            this.emit('pollsSnapshot', payload?.polls || []);
        });
        this.signaling.on('spotlight_updated', (payload) => {
            this.emit('spotlightUpdated', payload);
        });
        this.signaling.on('pinned_message_updated', (payload) => {
            this.emit('pinnedMessageUpdated', payload?.message ?? null);
        });
        this.signaling.on('lobby_message_received', (payload) => {
            this.emit('lobbyMessageReceived', payload);
        });
        this.signaling.on('error', (payload) => {
            this.emit('error', payload);
        });
        this.signaling.on('close', () => {
            this.setState('disconnected');
            this.emit('disconnected');
        });
        this.signaling.on('reconnecting', (data) => {
            this.setState('reconnecting');
            this.emit('reconnecting', data);
        });
    }
    async connect(url, token) {
        this.setState('connecting');
        await this.signaling.connect(url, token);
    }
    async join(roomId, peerName, metadata) {
        this.lastPeerName = peerName;
        this.lastMetadata = metadata;
        this.signaling.send('join', {
            room_id: roomId,
            peer_name: peerName,
            metadata,
        });
    }
    async switchRoom(targetRoomId) {
        this.closePeerConnection();
        this.e2ee.clear();
        this.peers.clear();
        this.tracks.clear();
        this.roomId = null;
        await this.join(targetRoomId, this.lastPeerName, this.lastMetadata);
    }
    kickPeer(targetPeerId, reason) {
        this.signaling.send('kick_peer', { target_peer_id: targetPeerId, reason });
    }
    mutePeer(targetPeerId, kind = 'audio') {
        this.signaling.send('mute_peer', { target_peer_id: targetPeerId, kind });
    }
    setRoomLock(locked) {
        this.signaling.send('set_room_lock', { locked });
    }
    setLobbyEnabled(enabled) {
        this.signaling.send('set_lobby_enabled', { enabled });
    }
    approveWaitingPeer(targetPeerId) {
        this.signaling.send('approve_waiting_peer', { target_peer_id: targetPeerId });
    }
    rejectWaitingPeer(targetPeerId, reason) {
        this.signaling.send('reject_waiting_peer', { target_peer_id: targetPeerId, reason });
    }
    updatePeerRole(targetPeerId, role) {
        this.signaling.send('update_peer_role', { target_peer_id: targetPeerId, role });
    }
    createBreakoutRooms(names) {
        this.signaling.send('create_breakout_rooms', { names });
    }
    assignBreakoutPeer(targetPeerId, breakoutRoomId) {
        this.signaling.send('assign_breakout_peer', {
            target_peer_id: targetPeerId,
            breakout_room_id: breakoutRoomId,
        });
    }
    broadcastToBreakouts(message) {
        this.signaling.send('broadcast_to_breakouts', { message });
    }
    closeBreakoutRooms() {
        this.signaling.send('close_breakout_rooms');
    }
    async enableE2ee(passphrase) {
        const scope = this.roomId || 'default-room';
        const keyId = await this.e2ee.setRoomPassphrase(scope, passphrase);
        this.e2ee.attachToPeerConnection(this.pc);
        return keyId;
    }
    async sendEncryptedChat(plaintext, destinationPeerIds = []) {
        const enc = await this.e2ee.encryptText(plaintext);
        this.signaling.send('encrypted_message', {
            destination_peer_ids: destinationPeerIds,
            key_id: enc.keyId,
            iv_b64: enc.ivB64,
            ciphertext_b64: enc.ciphertextB64,
            sender_pub_key_b64: enc.senderPubKeyB64,
        });
    }
    announceE2eeKey(keyId, publicKeyB64) {
        this.signaling.send('e2ee_key_announce', {
            key_id: keyId,
            public_key_b64: publicKeyB64,
        });
    }
    sendWhiteboardOp(op) {
        this.signaling.send('whiteboard_update', {
            op_id: op.id,
            kind: op.kind,
            payload: op.payload,
        });
    }
    requestWhiteboardSync() {
        this.signaling.send('whiteboard_sync_request');
    }
    createPoll(question, options) {
        this.signaling.send('create_poll', { question, options });
    }
    votePoll(pollId, optionIndex) {
        this.signaling.send('vote_poll', { poll_id: pollId, option_index: optionIndex });
    }
    closePoll(pollId) {
        this.signaling.send('close_poll', { poll_id: pollId });
    }
    requestPollsSync() {
        this.signaling.send('polls_sync_request');
    }
    setSpotlight(peerId) {
        this.signaling.send('set_spotlight', { peer_id: peerId });
    }
    pinMessage(text) {
        this.signaling.send('pin_message', { text });
    }
    unpinMessage() {
        this.signaling.send('unpin_message');
    }
    sendLobbyMessage(text, targetPeerId) {
        this.signaling.send('send_lobby_message', {
            target_peer_id: targetPeerId ?? null,
            text,
        });
    }
    async publishTrack(track, options) {
        const kind = track.kind === 'video' ? 'video' : 'audio';
        const source = options?.source || (kind === 'video' ? 'camera' : 'microphone');
        const useSimulcast = kind === 'video' && Boolean(options?.simulcast);
        const layers = options?.layers || (useSimulcast ? ['low', 'medium', 'high'] : ['high']);
        this.localTracks.set(source, track);
        const pc = this.ensurePeerConnection();
        if (pc && typeof pc.addTransceiver === 'function') {
            const transceiver = pc.addTransceiver(track, {
                direction: 'sendonly',
                sendEncodings: kind === 'video' ? (0, sdp_js_1.buildSimulcastEncodings)(useSimulcast) : undefined,
            });
            if (kind === 'video' && typeof transceiver.sender.getParameters === 'function') {
                const params = transceiver.sender.getParameters();
                params.degradationPreference = 'maintain-framerate';
                transceiver.sender.setParameters(params).catch(() => { });
            }
            this.localSenders.set(source, transceiver.sender);
            if (this.state === 'in_room') {
                await this.negotiateOffer().catch(() => { });
            }
        }
        this.signaling.send('publish_track', {
            kind,
            source,
            layers,
        });
    }
    async replaceLocalTrack(source, nextTrack) {
        const sender = this.localSenders.get(source);
        if (!sender)
            return false;
        await sender.replaceTrack(nextTrack);
        this.localTracks.set(source, nextTrack);
        return true;
    }
    async unpublishTrack(trackId) {
        let matchedKey = null;
        if (this.localSenders.has(trackId) || this.localTracks.has(trackId)) {
            matchedKey = trackId;
        }
        else {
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
                }
                catch {
                }
            }
            this.localSenders.delete(matchedKey);
            this.localTracks.delete(matchedKey);
            if (this.state === 'in_room') {
                await this.negotiateOffer().catch(() => { });
            }
        }
        this.signaling.send('unpublish_track', {
            track_id: trackId,
        });
    }
    async subscribe(trackId, options) {
        const info = this.tracks.get(trackId);
        const pc = this.ensurePeerConnection();
        if (pc &&
            typeof pc.addTransceiver === 'function' &&
            !this.subscribedTransceivers.has(trackId)) {
            const kind = info?.kind === 'audio' || info?.kind === 'screen_audio' ? 'audio' : 'video';
            const transceiver = pc.addTransceiver(kind, { direction: 'recvonly' });
            this.subscribedTransceivers.set(trackId, transceiver);
            if (this.state === 'in_room') {
                await this.negotiateOffer().catch(() => { });
            }
        }
        this.signaling.send('subscribe', {
            track_id: trackId,
            preferred_layer: options?.preferredLayer,
        });
    }
    async setPreferredLayer(trackId, layer) {
        this.signaling.send('layer_select', {
            track_id: trackId,
            layer,
        });
    }
    async sendData(payload, options) {
        this.signaling.send('data_message', {
            destination_peer_ids: options?.destinationPeerIds || [],
            payload,
            reliable: options?.reliable ?? true,
        });
    }
    sendCaption(text, options) {
        const trimmed = text.trim();
        if (!trimmed)
            return;
        this.signaling.send('caption', {
            text: trimmed.slice(0, 500),
            language: options?.language ?? 'id-ID',
            is_final: options?.isFinal ?? true,
        });
    }
    async startRecording(apiBaseUrl, options) {
        if (!this.roomId) {
            throw new Error('Cannot start recording before joining a room');
        }
        const base = apiBaseUrl.replace(/\/$/, '');
        const headers = { 'Content-Type': 'application/json' };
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
    async stopRecording(apiBaseUrl, sessionId, authToken) {
        const base = apiBaseUrl.replace(/\/$/, '');
        const headers = { 'Content-Type': 'application/json' };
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
    closePeerConnection() {
        this.statsMonitor.stop();
        if (this.pc) {
            this.pc.close();
            this.pc = null;
        }
        this.localSenders.clear();
        this.subscribedTransceivers.clear();
        this.pendingRemoteCandidates = [];
    }
    async leave() {
        this.signaling.send('leave');
        this.closePeerConnection();
        this.e2ee.clear();
        this.roomId = null;
        this.peers.clear();
        this.tracks.clear();
        this.setState('connected');
        this.emit('roomLeft');
    }
    disconnect() {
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
exports.AlvioRoom = AlvioRoom;
//# sourceMappingURL=room.js.map