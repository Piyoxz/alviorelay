//! Single-port UDP SFU media engine integrating `str0m` transports with `alvio-sfu` routing.

use alvio_core::{AlvioError, AlvioResult, PeerId, RoomId, StreamKind, StreamLayer, TrackId};
use alvio_egress::MediaTap;
use alvio_hooks::{WebhookDispatcher, WebhookEvent};
use alvio_observe::get_metrics;
use alvio_protocol::{ActiveSpeakerInfo, SignalMessage, TrackInfo};
use alvio_sfu::{
    ActiveSpeakerDetector, BweController, DataMessage, DataRouter, DynacastController,
    KeyframeKind, RtpQualityTracker, RtpRouter, SpeakerLevel, StreamConsumer, StreamSource,
    SubscriptionDecision,
};
use alvio_signal::{MediaBridge, RoomRegistry};
use alvio_webrtc::{
    AlvioDataPacket, AlvioRtpPacket, AlvioTransport, AlvioTransportOutput, KeyframeRequestKind,
};
use dashmap::DashMap;
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

const MEDIA_TICK_INTERVAL: Duration = Duration::from_millis(20);
const SPEAKER_PURGE_INTERVAL: Duration = Duration::from_millis(500);
const RECV_BUF_SIZE: usize = 2048;

/// Per-room SFU routing, active-speaker, dynacast, BWE, quality, and DataChannel state.
pub struct RoomMediaState {
    pub router: RtpRouter,
    pub speaker_detector: ActiveSpeakerDetector,
    pub dynacast: DynacastController,
    pub data_router: DataRouter,
    pub bwe_by_peer: DashMap<PeerId, BweController>,
    pub quality_by_ssrc: DashMap<u32, Mutex<RtpQualityTracker>>,
    pub track_to_ssrc: DashMap<TrackId, u32>,
    pub ssrc_to_peer: DashMap<u32, PeerId>,
    pub ssrc_is_audio: DashMap<u32, bool>,
    pub peer_ssrcs: DashMap<PeerId, Vec<u32>>,
    pub peer_ids: RwLock<Vec<PeerId>>,
    created_at: Instant,
    peer_joined_at: DashMap<PeerId, Instant>,
    last_speakers: Mutex<Vec<SpeakerLevel>>,
    next_tx_ssrc: AtomicU32,
}

impl Default for RoomMediaState {
    fn default() -> Self {
        Self::new()
    }
}

impl RoomMediaState {
    pub fn new() -> Self {
        Self {
            router: RtpRouter::new(),
            speaker_detector: ActiveSpeakerDetector::default(),
            dynacast: DynacastController::default(),
            data_router: DataRouter::new(),
            bwe_by_peer: DashMap::new(),
            quality_by_ssrc: DashMap::new(),
            track_to_ssrc: DashMap::new(),
            ssrc_to_peer: DashMap::new(),
            ssrc_is_audio: DashMap::new(),
            peer_ssrcs: DashMap::new(),
            peer_ids: RwLock::new(Vec::new()),
            created_at: Instant::now(),
            peer_joined_at: DashMap::new(),
            last_speakers: Mutex::new(Vec::new()),
            next_tx_ssrc: AtomicU32::new(0x5000_0001),
        }
    }

    fn alloc_tx_ssrc(&self) -> u32 {
        self.next_tx_ssrc.fetch_add(1, Ordering::Relaxed)
    }

    fn ensure_peer_registered(&self, peer_id: &PeerId) -> bool {
        let mut peers = self.peer_ids.write();
        if !peers.contains(peer_id) {
            peers.push(peer_id.clone());
            drop(peers);
            self.peer_joined_at.insert(peer_id.clone(), Instant::now());
            self.data_router.register_peer(peer_id.clone());
            self.bwe_by_peer.entry(peer_id.clone()).or_default();
            true
        } else {
            false
        }
    }

    fn remove_peer(&self, peer_id: &PeerId) -> Option<u64> {
        let joined_duration = self
            .peer_joined_at
            .remove(peer_id)
            .map(|(_, at)| at.elapsed().as_secs());
        self.peer_ids.write().retain(|id| id != peer_id);
        self.speaker_detector.remove_peer(peer_id);
        self.data_router.unregister_peer(peer_id);
        self.bwe_by_peer.remove(peer_id);
        self.router.remove_consumer_from_all(peer_id);

        if let Some((_, ssrcs)) = self.peer_ssrcs.remove(peer_id) {
            for ssrc in ssrcs {
                self.router.unregister_source(ssrc);
                self.ssrc_to_peer.remove(&ssrc);
                self.ssrc_is_audio.remove(&ssrc);
                self.quality_by_ssrc.remove(&ssrc);
                self.track_to_ssrc.retain(|_, v| *v != ssrc);
            }
        }
        joined_duration
    }
}

struct PeerMediaSession {
    room_id: RoomId,
    peer_id: PeerId,
    transport: Mutex<AlvioTransport>,
    remote_addr: RwLock<Option<SocketAddr>>,
}

enum PendingPeerEvent {
    Rtp {
        packet: AlvioRtpPacket,
        audio_level: Option<(u32, bool, u8)>,
    },
    Connected,
    Disconnected,
    KeyframeRequest {
        kind: KeyframeRequestKind,
    },
    EgressBitrateEstimate(u64),
    DataChannelData(AlvioDataPacket),
}

/// Snapshot exposed by `GET /api/sfu/stats`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SfuEngineStats {
    pub active_rooms: usize,
    pub active_peers: usize,
    pub active_sources: usize,
    pub active_recordings: usize,
    pub packets_in: u64,
    pub packets_out: u64,
    pub packets_dropped: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub pli_requests: u64,
    pub data_packets: u64,
    pub dominant_speakers: BTreeMap<String, String>,
    pub udp_bind_addr: String,
}

struct SfuMediaEngineInner {
    socket: Arc<UdpSocket>,
    local_addr: SocketAddr,
    external_ip: Option<IpAddr>,
    rooms: DashMap<RoomId, Arc<RoomMediaState>>,
    peers: DashMap<PeerId, Arc<PeerMediaSession>>,
    addr_to_peer: DashMap<SocketAddr, PeerId>,
    webhooks: RwLock<Option<WebhookDispatcher>>,
    signaling_registry: RwLock<Option<RoomRegistry>>,
    room_taps: DashMap<RoomId, Arc<MediaTap>>,
    has_active_taps: AtomicBool,
}

/// Single-port multiplexed UDP WebRTC SFU media engine.
#[derive(Clone)]
pub struct SfuMediaEngine {
    inner: Arc<SfuMediaEngineInner>,
}

impl SfuMediaEngine {
    /// Binds a single shared UDP socket for multiplexed ICE/DTLS/SRTP/SCTP traffic.
    pub async fn bind(bind_addr: SocketAddr, external_ip: Option<IpAddr>) -> AlvioResult<Self> {
        let socket = UdpSocket::bind(bind_addr).await.map_err(|e| {
            AlvioError::Transport(format!("Failed to bind SFU UDP socket on {bind_addr}: {e}"))
        })?;
        let local_addr = socket.local_addr().map_err(|e| {
            AlvioError::Transport(format!("Failed to inspect SFU UDP local_addr: {e}"))
        })?;

        info!(%local_addr, ?external_ip, "SFU single-port UDP media socket bound");
        Ok(Self {
            inner: Arc::new(SfuMediaEngineInner {
                socket: Arc::new(socket),
                local_addr,
                external_ip,
                rooms: DashMap::new(),
                peers: DashMap::new(),
                addr_to_peer: DashMap::new(),
                webhooks: RwLock::new(None),
                signaling_registry: RwLock::new(None),
                room_taps: DashMap::new(),
                has_active_taps: AtomicBool::new(false),
            }),
        })
    }

    /// Attaches a webhook dispatcher for room, peer, and track lifecycle events.
    pub fn set_webhooks(&self, dispatcher: WebhookDispatcher) {
        *self.inner.webhooks.write() = Some(dispatcher);
    }

    /// Attaches the signaling room registry for broadcasting active speaker updates.
    pub fn set_signaling_registry(&self, registry: RoomRegistry) {
        *self.inner.signaling_registry.write() = Some(registry);
    }

    /// Attaches a non-blocking egress [`MediaTap`] for `room_id`.
    pub fn attach_egress_tap(&self, room_id: &RoomId, tap: Arc<MediaTap>) {
        self.inner.room_taps.insert(room_id.clone(), tap);
        self.inner.has_active_taps.store(true, Ordering::Release);
    }

    /// Detaches any active egress [`MediaTap`] for `room_id`.
    pub fn detach_egress_tap(&self, room_id: &RoomId) {
        self.inner.room_taps.remove(room_id);
        let still_active = !self.inner.room_taps.is_empty();
        self.inner
            .has_active_taps
            .store(still_active, Ordering::Release);
    }

    /// Returns `true` when at least one room currently has an active egress tap.
    pub fn has_active_taps(&self) -> bool {
        self.inner.has_active_taps.load(Ordering::Relaxed)
    }

    fn emit_webhook(&self, event: WebhookEvent) {
        let dispatcher = self.inner.webhooks.read().clone();
        if let Some(d) = dispatcher {
            if d.is_enabled() {
                get_metrics()
                    .webhooks_dispatched
                    .fetch_add(1, Ordering::Relaxed);
                let _ = d.dispatch(event);
            }
        }
    }

    /// Returns the actual bound local UDP socket address.
    pub fn local_addr(&self) -> SocketAddr {
        self.inner.local_addr
    }

    /// Returns or initializes the media state for `room_id`.
    pub fn get_or_create_room(&self, room_id: &RoomId) -> Arc<RoomMediaState> {
        if let Some(existing) = self.inner.rooms.get(room_id) {
            return Arc::clone(existing.value());
        }
        let mut created = false;
        let room = self
            .inner
            .rooms
            .entry(room_id.clone())
            .or_insert_with(|| {
                created = true;
                Arc::new(RoomMediaState::new())
            })
            .clone();
        if created {
            self.emit_webhook(WebhookEvent::room_created(room_id));
        }
        room
    }

    /// Explicitly registers a publisher RTP stream source inside `room_id`.
    pub fn register_source(
        &self,
        room_id: &RoomId,
        track_id: TrackId,
        owner: PeerId,
        ssrc: u32,
        kind: StreamKind,
        clock_rate: u32,
    ) {
        let room = self.get_or_create_room(room_id);
        let is_audio = kind == StreamKind::Audio;
        let source = Arc::new(StreamSource::new(
            track_id.clone(),
            owner.clone(),
            ssrc,
            kind,
            clock_rate,
        ));
        room.router.register_source(source);
        room.track_to_ssrc.insert(track_id, ssrc);
        room.ssrc_to_peer.insert(ssrc, owner.clone());
        room.ssrc_is_audio.insert(ssrc, is_audio);
        room.peer_ssrcs.entry(owner).or_default().push(ssrc);
        self.sync_gauges();
    }

    /// Explicitly attaches a consumer subscription to an active source in `room_id`.
    pub fn attach_consumer(
        &self,
        room_id: &RoomId,
        source_ssrc: u32,
        subscriber_peer_id: PeerId,
        target_ssrc: u32,
        target_layer: StreamLayer,
    ) {
        let room = self.get_or_create_room(room_id);
        let consumer = Arc::new(StreamConsumer::new(
            subscriber_peer_id.as_str().to_string(),
            subscriber_peer_id,
            target_ssrc,
            1,
            target_layer,
        ));
        room.router.add_consumer(source_ssrc, consumer);
    }

    /// Spawns the single-port UDP receive/timeout/forwarding event loop.
    pub fn spawn_media_loop(&self) -> JoinHandle<()> {
        let engine = self.clone();
        tokio::spawn(async move {
            let mut recv_buf = [0u8; RECV_BUF_SIZE];
            let mut forward_buf: Vec<(PeerId, u64, AlvioRtpPacket)> = Vec::with_capacity(64);
            let mut tx_queue: Vec<(SocketAddr, Vec<u8>)> = Vec::with_capacity(64);
            let mut events: Vec<PendingPeerEvent> = Vec::with_capacity(32);

            let mut tick = tokio::time::interval(MEDIA_TICK_INTERVAL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_purge = Instant::now();

            loop {
                tokio::select! {
                    recv_res = engine.inner.socket.recv_from(&mut recv_buf) => {
                        match recv_res {
                            Ok((len, src_addr)) => {
                                let now = Instant::now();
                                let data = &recv_buf[..len];
                                if let Some(peer) = engine.resolve_peer_for_udp(now, src_addr, data) {
                                    events.clear();
                                    {
                                        let mut transport = peer.transport.lock();
                                        if let Err(e) = transport.handle_input(now, src_addr, data) {
                                            debug!(peer = %peer.peer_id, %src_addr, error = %e, "Transport handle_input error");
                                        }
                                        drain_transport_outputs(&mut transport, &mut tx_queue, &mut events);
                                    }
                                    engine.process_peer_events(
                                        &peer,
                                        now,
                                        &mut events,
                                        &mut forward_buf,
                                        &mut tx_queue,
                                    );
                                    engine.flush_tx_queue(&mut tx_queue).await;
                                } else {
                                    get_metrics().packets_dropped.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            Err(e) => {
                                warn!(error = %e, "SFU UDP recv_from error");
                                tokio::task::yield_now().await;
                            }
                        }
                    }
                    _ = tick.tick() => {
                        let now = Instant::now();
                        let snapshot: Vec<Arc<PeerMediaSession>> = engine
                            .inner
                            .peers
                            .iter()
                            .map(|entry| Arc::clone(entry.value()))
                            .collect();

                        for peer in snapshot {
                            events.clear();
                            let alive = {
                                let mut transport = peer.transport.lock();
                                if !transport.is_alive() {
                                    false
                                } else {
                                    if let Err(e) = transport.handle_timeout(now) {
                                        debug!(peer = %peer.peer_id, error = %e, "Transport handle_timeout error");
                                    }
                                    drain_transport_outputs(&mut transport, &mut tx_queue, &mut events);
                                    true
                                }
                            };
                            if !alive {
                                engine.on_peer_left_reason(&peer.room_id, &peer.peer_id, "transport_closed");
                                continue;
                            }
                            engine.process_peer_events(
                                &peer,
                                now,
                                &mut events,
                                &mut forward_buf,
                                &mut tx_queue,
                            );
                        }
                        engine.flush_tx_queue(&mut tx_queue).await;

                        if now.saturating_duration_since(last_purge) >= SPEAKER_PURGE_INTERVAL {
                            last_purge = now;
                            engine.run_periodic_room_tasks(now);
                            engine.sync_gauges();
                        }
                    }
                }
            }
        })
    }

    /// Returns a point-in-time snapshot of SFU engine metrics and dominant speakers.
    pub fn stats(&self) -> SfuEngineStats {
        let metrics = get_metrics();
        let now = Instant::now();
        let mut active_sources = 0usize;
        let mut dominant_speakers = BTreeMap::new();

        for entry in self.inner.rooms.iter() {
            let room = entry.value();
            active_sources += room.router.active_source_count();
            if let Some(speaker) = room.speaker_detector.dominant_speaker(now) {
                dominant_speakers.insert(entry.key().to_string(), speaker.to_string());
            }
        }

        SfuEngineStats {
            active_rooms: self.inner.rooms.len(),
            active_peers: self.inner.peers.len(),
            active_sources,
            active_recordings: self.inner.room_taps.len(),
            packets_in: metrics.packets_in.load(Ordering::Relaxed),
            packets_out: metrics.packets_out.load(Ordering::Relaxed),
            packets_dropped: metrics.packets_dropped.load(Ordering::Relaxed),
            bytes_in: metrics.bytes_in.load(Ordering::Relaxed),
            bytes_out: metrics.bytes_out.load(Ordering::Relaxed),
            pli_requests: metrics.pli_requests.load(Ordering::Relaxed),
            data_packets: metrics.data_packets.load(Ordering::Relaxed),
            dominant_speakers,
            udp_bind_addr: self.inner.local_addr.to_string(),
        }
    }

    fn resolve_peer_for_udp(
        &self,
        now: Instant,
        src_addr: SocketAddr,
        data: &[u8],
    ) -> Option<Arc<PeerMediaSession>> {
        if let Some(peer_id_ref) = self.inner.addr_to_peer.get(&src_addr) {
            if let Some(peer) = self.inner.peers.get(peer_id_ref.value()) {
                let peer = Arc::clone(peer.value());
                if peer.transport.lock().accepts_udp(now, src_addr, data) {
                    return Some(peer);
                }
            }
        }

        let candidates: Vec<Arc<PeerMediaSession>> = self
            .inner
            .peers
            .iter()
            .map(|entry| Arc::clone(entry.value()))
            .collect();

        for peer in candidates {
            let accepts = peer.transport.lock().accepts_udp(now, src_addr, data);
            if accepts {
                let mut remote = peer.remote_addr.write();
                if let Some(prev) = *remote {
                    if prev != src_addr {
                        self.inner
                            .addr_to_peer
                            .remove_if(&prev, |_, id| id == &peer.peer_id);
                    }
                }
                *remote = Some(src_addr);
                drop(remote);
                self.inner
                    .addr_to_peer
                    .insert(src_addr, peer.peer_id.clone());
                return Some(peer);
            }
        }

        None
    }

    fn process_peer_events(
        &self,
        peer: &Arc<PeerMediaSession>,
        now: Instant,
        events: &mut Vec<PendingPeerEvent>,
        forward_buf: &mut Vec<(PeerId, u64, AlvioRtpPacket)>,
        tx_queue: &mut Vec<(SocketAddr, Vec<u8>)>,
    ) {
        let Some(room) = self.inner.rooms.get(&peer.room_id).map(|r| Arc::clone(&r)) else {
            events.clear();
            return;
        };

        for event in events.drain(..) {
            match event {
                PendingPeerEvent::Connected => {
                    info!(room = %peer.room_id, peer = %peer.peer_id, "SFU peer DTLS-SRTP connected");
                    self.wire_existing_sources_for_peer(&room, &peer.peer_id, peer);
                }
                PendingPeerEvent::Disconnected => {
                    info!(room = %peer.room_id, peer = %peer.peer_id, "SFU peer disconnected");
                    self.on_peer_left_reason(&peer.room_id, &peer.peer_id, "disconnected");
                }
                PendingPeerEvent::Rtp {
                    packet,
                    audio_level,
                } => {
                    self.handle_rtp_packet(
                        &room,
                        &peer.room_id,
                        &peer.peer_id,
                        packet,
                        audio_level,
                        now,
                        forward_buf,
                        tx_queue,
                    );
                }
                PendingPeerEvent::KeyframeRequest { kind } => {
                    let sfu_kind = match kind {
                        KeyframeRequestKind::Pli => KeyframeKind::Pli,
                        KeyframeRequestKind::Fir => KeyframeKind::Fir,
                    };
                    get_metrics().pli_requests.fetch_add(1, Ordering::Relaxed);
                    self.forward_keyframe_request(
                        &room,
                        &peer.peer_id,
                        sfu_kind,
                        kind,
                        now,
                        tx_queue,
                    );
                }
                PendingPeerEvent::EgressBitrateEstimate(bps) => {
                    if let Some(bwe) = room.bwe_by_peer.get(&peer.peer_id) {
                        let (loss, rtt) = room
                            .peer_ssrcs
                            .get(&peer.peer_id)
                            .map(|ssrcs| {
                                let mut max_loss = 0.0f32;
                                let mut max_rtt = 0u32;
                                for ssrc in ssrcs.iter() {
                                    if let Some(q) = room.quality_by_ssrc.get(ssrc) {
                                        let snap = q.lock().snapshot();
                                        max_loss = max_loss.max(snap.loss_ratio);
                                        max_rtt = max_rtt.max(snap.rtt_ms);
                                    }
                                }
                                (max_loss, max_rtt)
                            })
                            .unwrap_or((0.0, 0));
                        bwe.update_estimate(bps, loss, rtt);
                    }
                }
                PendingPeerEvent::DataChannelData(data_pkt) => {
                    get_metrics().data_packets.fetch_add(1, Ordering::Relaxed);
                    let msg = DataMessage {
                        sender_peer_id: peer.peer_id.clone(),
                        label: data_pkt.label,
                        binary: data_pkt.binary,
                        payload: data_pkt.data,
                    };
                    let recipients = room.data_router.route_broadcast(&msg);
                    let mut scratch_events = Vec::new();
                    for target_peer_id in recipients {
                        let Some(target_peer) = self.inner.peers.get(&target_peer_id) else {
                            continue;
                        };
                        let target_peer = Arc::clone(target_peer.value());
                        let mut transport = target_peer.transport.lock();
                        match transport.send_data_by_label(&msg.label, msg.binary, &msg.payload) {
                            Ok(true) => {
                                let _ = transport.handle_timeout(now);
                                drain_transport_outputs(
                                    &mut transport,
                                    tx_queue,
                                    &mut scratch_events,
                                );
                            }
                            Ok(false) => {}
                            Err(e) => {
                                debug!(peer = %target_peer_id, label = %msg.label, error = %e, "DataChannel relay failed");
                            }
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_rtp_packet(
        &self,
        room: &Arc<RoomMediaState>,
        room_id: &RoomId,
        publisher_peer_id: &PeerId,
        packet: AlvioRtpPacket,
        audio_level: Option<(u32, bool, u8)>,
        now: Instant,
        forward_buf: &mut Vec<(PeerId, u64, AlvioRtpPacket)>,
        tx_queue: &mut Vec<(SocketAddr, Vec<u8>)>,
    ) {
        let metrics = get_metrics();
        metrics.record_packet_in(packet.payload.len() as u64);

        if self.inner.has_active_taps.load(Ordering::Relaxed) {
            if let Some(tap) = self.inner.room_taps.get(room_id) {
                tap.value().push_packet(packet.clone());
            }
        }

        if let Some((_ssrc, voice, dbov)) = audio_level {
            room.speaker_detector
                .record_audio_level(publisher_peer_id, dbov, voice, now);
        }

        let ssrc = packet.header.ssrc;
        if !room.ssrc_to_peer.contains_key(&ssrc) {
            let is_audio = packet.header.payload_type == 111 || audio_level.is_some();
            let (kind, clock_rate) = if is_audio {
                (StreamKind::Audio, 48_000)
            } else {
                (StreamKind::Video, 90_000)
            };
            let track_id = TrackId::new(format!("trk_{}_{}", publisher_peer_id.as_str(), ssrc));
            self.register_source(
                room_id,
                track_id,
                publisher_peer_id.clone(),
                ssrc,
                kind,
                clock_rate,
            );
            room.quality_by_ssrc
                .entry(ssrc)
                .or_insert_with(|| Mutex::new(RtpQualityTracker::new(clock_rate)));
            self.wire_room_subscribers(room, publisher_peer_id, ssrc, is_audio);
        }

        if let Some(tracker) = room.quality_by_ssrc.get(&ssrc) {
            tracker
                .lock()
                .on_packet(packet.header.sequence_number, packet.header.timestamp, now);
        }

        let is_audio = room.ssrc_is_audio.get(&ssrc).map(|v| *v).unwrap_or(false);
        let is_keyframe = if is_audio {
            false
        } else {
            detect_video_keyframe(&packet.payload)
        };

        room.router
            .route_packet_with_targets_extended_into(&packet, is_keyframe, forward_buf);

        let mut follow_up = Vec::new();
        for (target_peer_id, ext_seq, fwd_pkt) in forward_buf.drain(..) {
            let Some(target_peer) = self.inner.peers.get(&target_peer_id) else {
                continue;
            };
            let target_peer = Arc::clone(target_peer.value());
            let mut local_events = Vec::new();
            let written = {
                let mut transport = target_peer.transport.lock();
                let ok = transport.write_rtp(
                    fwd_pkt.header.ssrc,
                    fwd_pkt.header.payload_type,
                    ext_seq,
                    fwd_pkt.header.timestamp,
                    fwd_pkt.header.marker,
                    now,
                    &fwd_pkt.payload,
                );
                if ok {
                    let _ = transport.handle_timeout(now);
                    drain_transport_outputs(&mut transport, tx_queue, &mut local_events);
                }
                ok
            };
            if written {
                metrics.record_packet_out(fwd_pkt.payload.len() as u64);
            }
            if !local_events.is_empty() {
                follow_up.push((target_peer, local_events));
            }
        }
        for (target_peer, evs) in follow_up {
            for ev in evs {
                if matches!(ev, PendingPeerEvent::Disconnected) {
                    self.on_peer_left_reason(
                        &target_peer.room_id,
                        &target_peer.peer_id,
                        "disconnected",
                    );
                }
            }
        }
    }

    fn wire_room_subscribers(
        &self,
        room: &Arc<RoomMediaState>,
        publisher_peer_id: &PeerId,
        source_ssrc: u32,
        is_audio: bool,
    ) {
        let peer_ids: Vec<PeerId> = room.peer_ids.read().clone();
        for sub_id in peer_ids {
            if sub_id == *publisher_peer_id {
                continue;
            }
            let Some(sub_peer) = self.inner.peers.get(&sub_id) else {
                continue;
            };
            let preferred_ssrc = room.alloc_tx_ssrc();
            let assigned = sub_peer
                .value()
                .transport
                .lock()
                .ensure_tx_stream(is_audio, preferred_ssrc);
            if let Some(target_ssrc) = assigned {
                room.router.remove_consumer(source_ssrc, sub_id.as_str());
                let consumer = Arc::new(StreamConsumer::new(
                    sub_id.as_str().to_string(),
                    sub_id,
                    target_ssrc,
                    1,
                    StreamLayer::High,
                ));
                room.router.add_consumer(source_ssrc, consumer);
            }
        }
    }

    fn wire_existing_sources_for_peer(
        &self,
        room: &Arc<RoomMediaState>,
        subscriber_peer_id: &PeerId,
        subscriber_peer: &Arc<PeerMediaSession>,
    ) {
        let sources: Vec<(u32, bool)> = room
            .ssrc_to_peer
            .iter()
            .filter(|entry| entry.value() != subscriber_peer_id)
            .map(|entry| {
                let ssrc = *entry.key();
                let is_audio = room.ssrc_is_audio.get(&ssrc).map(|v| *v).unwrap_or(false);
                (ssrc, is_audio)
            })
            .collect();

        for (source_ssrc, is_audio) in sources {
            let preferred_ssrc = room.alloc_tx_ssrc();
            let assigned = subscriber_peer
                .transport
                .lock()
                .ensure_tx_stream(is_audio, preferred_ssrc);
            if let Some(target_ssrc) = assigned {
                room.router
                    .remove_consumer(source_ssrc, subscriber_peer_id.as_str());
                let consumer = Arc::new(StreamConsumer::new(
                    subscriber_peer_id.as_str().to_string(),
                    subscriber_peer_id.clone(),
                    target_ssrc,
                    1,
                    StreamLayer::High,
                ));
                room.router.add_consumer(source_ssrc, consumer);
            }
        }
    }

    fn forward_keyframe_request(
        &self,
        room: &Arc<RoomMediaState>,
        requester: &PeerId,
        sfu_kind: KeyframeKind,
        str0m_kind: KeyframeRequestKind,
        now: Instant,
        tx_queue: &mut Vec<(SocketAddr, Vec<u8>)>,
    ) {
        let targets: Vec<(u32, PeerId)> = room
            .ssrc_to_peer
            .iter()
            .filter(|entry| {
                entry.value() != requester
                    && !room
                        .ssrc_is_audio
                        .get(entry.key())
                        .map(|v| *v)
                        .unwrap_or(false)
            })
            .map(|entry| (*entry.key(), entry.value().clone()))
            .collect();

        let mut scratch_events = Vec::new();
        for (ssrc, owner_id) in targets {
            if room.router.request_keyframe(ssrc, sfu_kind, now) {
                if let Some(owner) = self.inner.peers.get(&owner_id) {
                    let mut transport = owner.value().transport.lock();
                    if transport.request_keyframe(ssrc, str0m_kind) {
                        let _ = transport.handle_timeout(now);
                        drain_transport_outputs(&mut transport, tx_queue, &mut scratch_events);
                    }
                }
            }
        }
    }

    async fn flush_tx_queue(&self, tx_queue: &mut Vec<(SocketAddr, Vec<u8>)>) {
        for (dest, payload) in tx_queue.drain(..) {
            if let Err(e) = self.inner.socket.send_to(&payload, dest).await {
                debug!(%dest, error = %e, "Failed to send SFU UDP packet");
            }
        }
    }

    fn run_periodic_room_tasks(&self, now: Instant) {
        let registry = self.inner.signaling_registry.read().clone();
        let rooms: Vec<(RoomId, Arc<RoomMediaState>)> = self
            .inner
            .rooms
            .iter()
            .map(|entry| (entry.key().clone(), Arc::clone(entry.value())))
            .collect();

        for (room_id, room) in rooms {
            room.speaker_detector.purge_expired(now);
            let speakers = room.speaker_detector.active_speakers(now);

            let speakers_changed = {
                let mut prev = room.last_speakers.lock();
                if *prev != speakers {
                    *prev = speakers.clone();
                    true
                } else {
                    false
                }
            };

            if speakers_changed {
                if let Some(ref reg) = registry {
                    if let Some(session) = reg.get(&room_id) {
                        let speaker_infos = speakers
                            .iter()
                            .map(|s| ActiveSpeakerInfo {
                                peer_id: s.peer_id.clone(),
                                level_dbov: s.level_dbov,
                                speaking: s.speaking,
                            })
                            .collect();
                        session.broadcast(
                            None,
                            SignalMessage::ActiveSpeakersChanged {
                                speakers: speaker_infos,
                            },
                        );
                    }
                }
            }

            let peer_ids: Vec<PeerId> = room.peer_ids.read().clone();
            if peer_ids.len() < 2 {
                continue;
            }
            let publishers: Vec<PeerId> = peer_ids
                .iter()
                .filter(|pid| {
                    room.peer_ssrcs.get(*pid).is_some_and(|ssrcs| {
                        ssrcs
                            .iter()
                            .any(|ssrc| !room.ssrc_is_audio.get(ssrc).map(|v| *v).unwrap_or(false))
                    })
                })
                .cloned()
                .collect();
            if publishers.is_empty() {
                continue;
            }

            for sub_id in &peer_ids {
                let available_bps = room
                    .bwe_by_peer
                    .get(sub_id)
                    .map(|bwe| bwe.effective_bitrate_bps())
                    .unwrap_or(BweController::DEFAULT_INITIAL_BITRATE);
                let plan =
                    room.dynacast
                        .compute_plan(sub_id, &publishers, &speakers, &[], available_bps);

                for (pub_id, decision) in plan.decisions {
                    let Some(ssrcs) = room.peer_ssrcs.get(&pub_id) else {
                        continue;
                    };
                    for ssrc in ssrcs.iter() {
                        let is_audio = room.ssrc_is_audio.get(ssrc).map(|v| *v).unwrap_or(false);
                        if is_audio {
                            continue;
                        }
                        match decision {
                            SubscriptionDecision::Forward(layer) => {
                                room.router.resume_consumer(*ssrc, sub_id.as_str());
                                room.router
                                    .switch_consumer_layer(*ssrc, sub_id.as_str(), layer);
                            }
                            SubscriptionDecision::Paused => {
                                room.router.pause_consumer(*ssrc, sub_id.as_str());
                            }
                        }
                    }
                }
            }
        }
    }

    fn sync_gauges(&self) {
        let metrics = get_metrics();
        metrics
            .rooms_active
            .store(self.inner.rooms.len() as u64, Ordering::Relaxed);
        metrics
            .peers_active
            .store(self.inner.peers.len() as u64, Ordering::Relaxed);
        let tracks: usize = self
            .inner
            .rooms
            .iter()
            .map(|r| r.value().router.active_source_count())
            .sum();
        metrics
            .tracks_active
            .store(tracks as u64, Ordering::Relaxed);
    }
}

fn drain_transport_outputs(
    transport: &mut AlvioTransport,
    tx_queue: &mut Vec<(SocketAddr, Vec<u8>)>,
    events: &mut Vec<PendingPeerEvent>,
) {
    loop {
        match transport.poll_output() {
            Ok(Some(AlvioTransportOutput::Transmit {
                destination,
                contents,
            })) => {
                tx_queue.push((destination, contents));
            }
            Ok(Some(AlvioTransportOutput::Rtp(packet))) => {
                let audio_level = transport.take_audio_level();
                events.push(PendingPeerEvent::Rtp {
                    packet,
                    audio_level,
                });
            }
            Ok(Some(AlvioTransportOutput::Connected)) => {
                events.push(PendingPeerEvent::Connected);
            }
            Ok(Some(AlvioTransportOutput::Disconnected)) => {
                events.push(PendingPeerEvent::Disconnected);
            }
            Ok(Some(AlvioTransportOutput::KeyframeRequest { kind, .. })) => {
                events.push(PendingPeerEvent::KeyframeRequest { kind });
            }
            Ok(Some(AlvioTransportOutput::EgressBitrateEstimate(bps))) => {
                events.push(PendingPeerEvent::EgressBitrateEstimate(bps));
            }
            Ok(Some(AlvioTransportOutput::DataChannelData(pkt))) => {
                events.push(PendingPeerEvent::DataChannelData(pkt));
            }
            Ok(Some(AlvioTransportOutput::Timeout(_))) => {
                break;
            }
            Ok(Some(
                AlvioTransportOutput::DataChannelOpen { .. }
                | AlvioTransportOutput::DataChannelClose { .. },
            )) => {}
            Ok(None) => break,
            Err(e) => {
                debug!(error = %e, "Error polling WebRTC transport output");
                break;
            }
        }
    }
}

fn detect_video_keyframe(payload: &[u8]) -> bool {
    if payload.is_empty() {
        return false;
    }
    let b0 = payload[0];
    let has_ext = (b0 & 0x80) != 0;
    let start_part = (b0 & 0x10) != 0;
    let pid = b0 & 0x07;
    if start_part && pid == 0 {
        let mut off = 1usize;
        if has_ext {
            if off >= payload.len() {
                return false;
            }
            let ext = payload[off];
            off += 1;
            if (ext & 0x80) != 0 {
                if off >= payload.len() {
                    return false;
                }
                off += if (payload[off] & 0x80) != 0 { 2 } else { 1 };
            }
            if (ext & 0x40) != 0 {
                off += 1;
            }
            if (ext & 0x20) != 0 || (ext & 0x10) != 0 {
                off += 1;
            }
        }
        if off < payload.len() && (payload[off] & 0x01) == 0 {
            return true;
        }
    }
    let nal_type = b0 & 0x1F;
    nal_type == 5 || nal_type == 7
}

impl MediaBridge for SfuMediaEngine {
    fn on_peer_joined(&self, room_id: &RoomId, peer_id: &PeerId) {
        self.on_peer_joined_info(room_id, peer_id, peer_id.as_str(), None);
    }

    fn on_peer_joined_info(
        &self,
        room_id: &RoomId,
        peer_id: &PeerId,
        peer_name: &str,
        metadata: Option<&str>,
    ) {
        let room = self.get_or_create_room(room_id);
        let newly_joined = room.ensure_peer_registered(peer_id);
        if newly_joined {
            self.emit_webhook(WebhookEvent::peer_joined(
                room_id, peer_id, peer_name, metadata,
            ));
        }
        self.sync_gauges();
    }

    fn on_track_published(&self, room_id: &RoomId, peer_id: &PeerId, track: &TrackInfo) {
        self.emit_webhook(WebhookEvent::track_published(
            room_id, peer_id, &track.id, track.kind,
        ));
    }

    fn on_track_unpublished(&self, room_id: &RoomId, peer_id: &PeerId, track_id: &TrackId) {
        if let Some(room) = self.inner.rooms.get(room_id) {
            if let Some((_, ssrc)) = room.track_to_ssrc.remove(track_id) {
                room.router.unregister_source(ssrc);
                room.ssrc_to_peer.remove(&ssrc);
                room.ssrc_is_audio.remove(&ssrc);
                room.quality_by_ssrc.remove(&ssrc);
                if let Some(mut list) = room.peer_ssrcs.get_mut(peer_id) {
                    list.retain(|s| *s != ssrc);
                }
            }
        }
        self.emit_webhook(WebhookEvent::track_unpublished(room_id, peer_id, track_id));
    }

    fn on_subscribe(
        &self,
        room_id: &RoomId,
        peer_id: &PeerId,
        track_id: &TrackId,
        preferred_layer: Option<StreamLayer>,
    ) {
        if let Some(layer) = preferred_layer {
            self.on_layer_select(room_id, peer_id, track_id, layer);
        }
    }

    fn on_offer(
        &self,
        room_id: &RoomId,
        peer_id: &PeerId,
        sdp: &str,
    ) -> AlvioResult<Option<String>> {
        self.on_peer_joined(room_id, peer_id);

        let stale_room = self
            .inner
            .peers
            .get(peer_id)
            .filter(|existing| existing.room_id != *room_id)
            .map(|existing| existing.room_id.clone());
        if let Some(old_room) = stale_room {
            self.on_peer_left_reason(&old_room, peer_id, "room_switched");
        }

        let answer_sdp = if let Some(existing) = self.inner.peers.get(peer_id) {
            let session = Arc::clone(existing.value());
            let ans = session.transport.lock().accept_remote_offer(sdp)?;
            if let Some(room) = self.inner.rooms.get(room_id).map(|r| Arc::clone(&r)) {
                self.wire_existing_sources_for_peer(&room, peer_id, &session);
            }
            ans
        } else {
            let mut transport =
                AlvioTransport::with_external_ip(self.inner.local_addr, self.inner.external_ip)?;
            let answer = transport.accept_remote_offer(sdp)?;
            let session = Arc::new(PeerMediaSession {
                room_id: room_id.clone(),
                peer_id: peer_id.clone(),
                transport: Mutex::new(transport),
                remote_addr: RwLock::new(None),
            });
            self.inner.peers.insert(peer_id.clone(), session);
            answer
        };

        self.sync_gauges();
        Ok(Some(answer_sdp))
    }

    fn on_ice_candidate(
        &self,
        _room_id: &RoomId,
        peer_id: &PeerId,
        candidate: &str,
        _sdp_mid: Option<&str>,
        _sdp_mline_index: Option<u32>,
    ) -> AlvioResult<bool> {
        let trimmed = candidate.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("end-of-candidates") {
            return Ok(true);
        }

        let Some(peer) = self.inner.peers.get(peer_id) else {
            return Ok(false);
        };

        if let Err(e) = peer
            .value()
            .transport
            .lock()
            .add_remote_candidate_sdp(trimmed)
        {
            debug!(peer = %peer_id, error = %e, "Ignoring unparseable trickle ICE candidate");
        }
        Ok(true)
    }

    fn on_layer_select(
        &self,
        room_id: &RoomId,
        peer_id: &PeerId,
        track_id: &TrackId,
        layer: StreamLayer,
    ) {
        if let Some(room) = self.inner.rooms.get(room_id) {
            if let Some(ssrc) = room.value().track_to_ssrc.get(track_id) {
                room.value()
                    .router
                    .switch_consumer_layer(*ssrc, peer_id.as_str(), layer);
            }
        }
    }

    fn on_peer_left(&self, room_id: &RoomId, peer_id: &PeerId) {
        self.on_peer_left_reason(room_id, peer_id, "disconnected");
    }

    fn on_peer_left_reason(&self, room_id: &RoomId, peer_id: &PeerId, reason: &str) {
        let had_session = if let Some((_, peer)) = self.inner.peers.remove(peer_id) {
            if let Some(addr) = *peer.remote_addr.read() {
                self.inner
                    .addr_to_peer
                    .remove_if(&addr, |_, id| id == peer_id);
            }
            peer.transport.lock().disconnect();
            true
        } else {
            false
        };

        let mut duration_secs = None;
        let mut room_duration_secs = 0u64;
        if let Some(room) = self.inner.rooms.get(room_id) {
            duration_secs = room.value().remove_peer(peer_id);
            room_duration_secs = room.value().created_at.elapsed().as_secs();
        }

        if had_session || duration_secs.is_some() {
            self.emit_webhook(WebhookEvent::peer_left(
                room_id,
                peer_id,
                duration_secs.unwrap_or(0),
                reason,
            ));
        }

        let removed = self
            .inner
            .rooms
            .remove_if(room_id, |_, r| r.peer_ids.read().is_empty());
        if removed.is_some() {
            self.emit_webhook(WebhookEvent::room_destroyed(room_id, room_duration_secs));
        }

        self.sync_gauges();
    }
}
