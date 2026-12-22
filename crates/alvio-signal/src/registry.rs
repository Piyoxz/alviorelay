use alvio_core::{AlvioError, AlvioResult, PeerId, RoomId, TrackId};
use alvio_protocol::{
    BreakoutRoomInfo, PeerInfo, PeerRole, PinnedMessageInfo, PollInfo, PollOptionInfo,
    SignalEnvelope, SignalMessage, TrackInfo, WhiteboardOp,
};
use dashmap::DashMap;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::Sender;
use tracing::{debug, info};
use uuid::Uuid;

const MAX_WHITEBOARD_OPS: usize = 500;
const MAX_POLLS_PER_ROOM: usize = 50;
const MAX_POLL_OPTIONS: usize = 10;
pub const PEER_CHANNEL_CAPACITY: usize = 256;

#[derive(Debug)]
struct PollState {
    id: String,
    question: String,
    options: Vec<String>,
    votes: HashMap<PeerId, usize>,
    created_by_peer_id: PeerId,
    created_by_name: String,
    closed: bool,
    created_at_ms: u64,
}

impl PollState {
    fn to_info(&self) -> PollInfo {
        let mut counts = vec![0usize; self.options.len()];
        for &idx in self.votes.values() {
            if let Some(c) = counts.get_mut(idx) {
                *c += 1;
            }
        }
        let options = self
            .options
            .iter()
            .enumerate()
            .map(|(index, label)| PollOptionInfo {
                index,
                label: label.clone(),
                votes: counts[index],
            })
            .collect();
        PollInfo {
            id: self.id.clone(),
            question: self.question.clone(),
            options,
            created_by_peer_id: self.created_by_peer_id.clone(),
            created_by_name: self.created_by_name.clone(),
            closed: self.closed,
            total_votes: self.votes.len(),
            created_at_ms: self.created_at_ms,
        }
    }
}

/// Represents an active connected client peer in a Room.
pub struct PeerSession {
    pub id: PeerId,
    pub name: String,
    pub metadata: Option<String>,
    pub tx: Sender<SignalEnvelope>,
    pub role: RwLock<PeerRole>,
    active_room: RwLock<Option<(RoomId, Arc<RoomSession>)>>,
    waiting_room: RwLock<Option<Arc<RoomSession>>>,
    kicked: AtomicBool,
}

impl PeerSession {
    pub fn new(
        id: PeerId,
        name: String,
        metadata: Option<String>,
        tx: Sender<SignalEnvelope>,
    ) -> Self {
        Self::with_role(id, name, metadata, tx, PeerRole::Participant)
    }

    pub fn with_role(
        id: PeerId,
        name: String,
        metadata: Option<String>,
        tx: Sender<SignalEnvelope>,
        role: PeerRole,
    ) -> Self {
        Self {
            id,
            name,
            metadata,
            tx,
            role: RwLock::new(role),
            active_room: RwLock::new(None),
            waiting_room: RwLock::new(None),
            kicked: AtomicBool::new(false),
        }
    }

    pub fn role(&self) -> PeerRole {
        *self.role.read()
    }

    pub fn set_role(&self, role: PeerRole) {
        *self.role.write() = role;
    }

    pub fn set_active_room(&self, room: Option<Arc<RoomSession>>) {
        *self.active_room.write() = room.map(|r| (r.id.clone(), r));
    }

    pub fn active_room(&self) -> Option<(RoomId, Arc<RoomSession>)> {
        self.active_room.read().clone()
    }

    pub fn set_waiting_room(&self, room: Option<Arc<RoomSession>>) {
        *self.waiting_room.write() = room;
    }

    pub fn take_waiting_room(&self) -> Option<Arc<RoomSession>> {
        self.waiting_room.write().take()
    }

    pub fn is_kicked(&self) -> bool {
        self.kicked.load(Ordering::Relaxed)
    }

    pub fn mark_kicked(&self) {
        self.kicked.store(true, Ordering::Relaxed);
        *self.active_room.write() = None;
        *self.waiting_room.write() = None;
    }

    /// Sends a signaling message to this peer without blocking the caller.
    pub fn send(&self, msg: SignalMessage) -> bool {
        let envelope = SignalEnvelope::new(msg);
        self.tx.try_send(envelope).is_ok()
    }

    pub fn info(&self) -> PeerInfo {
        PeerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            metadata: self.metadata.clone(),
            role: self.role(),
        }
    }
}

/// Represents an active media room holding in-memory state.
pub struct RoomSession {
    pub id: RoomId,
    pub peers: DashMap<PeerId, Arc<PeerSession>>,
    pub tracks: DashMap<TrackId, TrackInfo>,
    pub max_peers: usize,
    pub created_at: Instant,
    locked: AtomicBool,
    lobby_enabled: AtomicBool,
    join_gate: Mutex<()>,
    next_breakout_id: AtomicU64,
    pub parent_room_id: RwLock<Option<RoomId>>,
    pub waiting_peers: DashMap<PeerId, Arc<PeerSession>>,
    pub breakout_rooms: DashMap<RoomId, String>,
    whiteboard_ops: Mutex<Vec<WhiteboardOp>>,
    polls: Mutex<Vec<PollState>>,
    spotlight_peer_id: RwLock<Option<PeerId>>,
    pinned_message: RwLock<Option<PinnedMessageInfo>>,
}

impl RoomSession {
    pub fn new(id: RoomId, max_peers: usize) -> Self {
        Self {
            id,
            peers: DashMap::new(),
            tracks: DashMap::new(),
            max_peers,
            created_at: Instant::now(),
            locked: AtomicBool::new(false),
            lobby_enabled: AtomicBool::new(false),
            join_gate: Mutex::new(()),
            next_breakout_id: AtomicU64::new(1),
            parent_room_id: RwLock::new(None),
            waiting_peers: DashMap::new(),
            breakout_rooms: DashMap::new(),
            whiteboard_ops: Mutex::new(Vec::new()),
            polls: Mutex::new(Vec::new()),
            spotlight_peer_id: RwLock::new(None),
            pinned_message: RwLock::new(None),
        }
    }

    pub fn next_breakout_room_id(&self) -> RoomId {
        let idx = self.next_breakout_id.fetch_add(1, Ordering::Relaxed);
        RoomId::new(format!("{}__bo_{idx}", self.id.as_str()))
    }

    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::Relaxed);
    }

    pub fn is_lobby_enabled(&self) -> bool {
        self.lobby_enabled.load(Ordering::Relaxed)
    }

    pub fn set_lobby_enabled(&self, enabled: bool) {
        self.lobby_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn has_host(&self) -> bool {
        self.peers
            .iter()
            .any(|e| e.value().role() == PeerRole::Host)
    }

    pub fn enqueue_waiting_peer(&self, peer: Arc<PeerSession>) {
        self.waiting_peers.insert(peer.id.clone(), peer);
    }

    pub fn take_waiting_peer(&self, peer_id: &PeerId) -> Option<Arc<PeerSession>> {
        self.waiting_peers.remove(peer_id).map(|(_, p)| p)
    }

    pub fn remove_waiting_peer(&self, peer_id: &PeerId) -> Option<Arc<PeerSession>> {
        self.take_waiting_peer(peer_id)
    }

    pub fn send_to_moderators(&self, msg: SignalMessage) {
        let envelope = SignalEnvelope::new(msg);
        for entry in self.peers.iter() {
            if entry.value().role().can_moderate() {
                let _ = entry.value().tx.try_send(envelope.clone());
            }
        }
    }

    pub fn kick_peer(&self, peer_id: &PeerId, reason: &str) -> Option<Arc<PeerSession>> {
        let peer = self.leave_peer(peer_id, reason)?;
        peer.mark_kicked();
        peer.send(SignalMessage::PeerKicked {
            reason: reason.to_string(),
        });
        Some(peer)
    }

    /// Relays an E2EE encrypted envelope untouched to targeted peers or room broadcast.
    #[allow(clippy::too_many_arguments)]
    pub fn send_encrypted_message(
        &self,
        source_peer_id: &PeerId,
        source_peer_name: &str,
        destination_peer_ids: &[PeerId],
        key_id: &str,
        iv_b64: &str,
        ciphertext_b64: &str,
        sender_pub_key_b64: Option<&str>,
        timestamp_ms: u64,
    ) {
        let msg = SignalMessage::EncryptedMessageReceived {
            source_peer_id: source_peer_id.clone(),
            source_peer_name: source_peer_name.to_string(),
            key_id: key_id.to_string(),
            iv_b64: iv_b64.to_string(),
            ciphertext_b64: ciphertext_b64.to_string(),
            sender_pub_key_b64: sender_pub_key_b64.map(str::to_string),
            timestamp_ms,
        };
        let envelope = SignalEnvelope::new(msg);
        if destination_peer_ids.is_empty() {
            for entry in self.peers.iter() {
                if entry.key() != source_peer_id {
                    let _ = entry.value().tx.try_send(envelope.clone());
                }
            }
        } else {
            for dest in destination_peer_ids {
                if let Some(peer) = self.peers.get(dest) {
                    let _ = peer.tx.try_send(envelope.clone());
                }
            }
        }
    }

    /// Records a collaborative whiteboard operation in room history (capped at 500 ops).
    pub fn record_whiteboard_op(&self, op: WhiteboardOp) -> bool {
        match op.kind.as_str() {
            "cursor" | "laser" => true,
            "clear" => {
                self.whiteboard_ops.lock().clear();
                true
            }
            "undo" => {
                let mut ops = self.whiteboard_ops.lock();
                if let Some(pos) = ops
                    .iter()
                    .rposition(|existing| existing.peer_id == op.peer_id)
                {
                    ops.remove(pos);
                }
                true
            }
            _ => {
                let mut ops = self.whiteboard_ops.lock();
                ops.push(op);
                if ops.len() > MAX_WHITEBOARD_OPS {
                    let overflow = ops.len() - MAX_WHITEBOARD_OPS;
                    ops.drain(0..overflow);
                }
                true
            }
        }
    }

    /// Returns a snapshot copy of stored collaborative whiteboard operations.
    pub fn whiteboard_snapshot(&self) -> Vec<WhiteboardOp> {
        self.whiteboard_ops.lock().clone()
    }

    pub fn create_poll(
        &self,
        creator_id: &PeerId,
        creator_name: &str,
        question: &str,
        raw_options: &[String],
    ) -> AlvioResult<PollInfo> {
        let q: String = question.trim().chars().take(240).collect();
        if q.is_empty() {
            return Err(AlvioError::Validation(
                "Poll question cannot be empty".to_string(),
            ));
        }
        let options: Vec<String> = raw_options
            .iter()
            .map(|o| o.trim().chars().take(120).collect::<String>())
            .filter(|o| !o.is_empty())
            .take(MAX_POLL_OPTIONS)
            .collect();
        if options.len() < 2 {
            return Err(AlvioError::Validation(
                "Poll requires at least 2 options".to_string(),
            ));
        }
        let mut polls = self.polls.lock();
        if polls.len() >= MAX_POLLS_PER_ROOM {
            polls.remove(0);
        }
        let poll = PollState {
            id: format!("poll_{}", Uuid::new_v4().simple()),
            question: q,
            options,
            votes: HashMap::new(),
            created_by_peer_id: creator_id.clone(),
            created_by_name: creator_name.to_string(),
            closed: false,
            created_at_ms: now_ms(),
        };
        let info = poll.to_info();
        polls.push(poll);
        Ok(info)
    }

    pub fn vote_poll(
        &self,
        poll_id: &str,
        voter_id: &PeerId,
        option_index: usize,
    ) -> AlvioResult<PollInfo> {
        let mut polls = self.polls.lock();
        let Some(poll) = polls.iter_mut().find(|p| p.id == poll_id) else {
            return Err(AlvioError::Validation(format!(
                "Poll '{poll_id}' not found"
            )));
        };
        if poll.closed {
            return Err(AlvioError::Validation("Poll is already closed".to_string()));
        }
        if option_index >= poll.options.len() {
            return Err(AlvioError::Validation(
                "Invalid poll option index".to_string(),
            ));
        }
        poll.votes.insert(voter_id.clone(), option_index);
        Ok(poll.to_info())
    }

    pub fn close_poll(&self, poll_id: &str, actor_id: &PeerId, is_mod: bool) -> AlvioResult<bool> {
        let mut polls = self.polls.lock();
        let Some(poll) = polls.iter_mut().find(|p| p.id == poll_id) else {
            return Ok(false);
        };
        if !is_mod && poll.created_by_peer_id != *actor_id {
            return Err(AlvioError::Authorization(
                "Only host/moderator or poll creator can close this poll".to_string(),
            ));
        }
        if poll.closed {
            return Ok(false);
        }
        poll.closed = true;
        Ok(true)
    }

    pub fn polls_snapshot(&self) -> Vec<PollInfo> {
        self.polls.lock().iter().map(PollState::to_info).collect()
    }

    pub fn set_spotlight(&self, peer_id: Option<PeerId>) {
        *self.spotlight_peer_id.write() = peer_id;
    }

    pub fn spotlight(&self) -> Option<PeerId> {
        self.spotlight_peer_id.read().clone()
    }

    pub fn set_pinned_message(&self, msg: Option<PinnedMessageInfo>) {
        *self.pinned_message.write() = msg;
    }

    pub fn pinned_message(&self) -> Option<PinnedMessageInfo> {
        self.pinned_message.read().clone()
    }

    /// Add a peer to this room atomically enforcing capacity and first-host election.
    pub fn join_peer_with_auto_host(
        &self,
        peer: Arc<PeerSession>,
        auto_host_if_empty: bool,
    ) -> AlvioResult<PeerRole> {
        let _guard = self.join_gate.lock();
        if self.peers.len() >= self.max_peers {
            return Err(AlvioError::RoomFull(self.id.clone()));
        }
        if auto_host_if_empty && !self.has_host() {
            peer.set_role(PeerRole::Host);
        }
        let role = peer.role();
        let info = peer.info();
        self.peers.insert(peer.id.clone(), peer);

        let sender_id = info.id.clone();
        self.broadcast(Some(&sender_id), SignalMessage::PeerJoined { peer: info });

        Ok(role)
    }

    /// Add a peer to this room.
    pub fn join_peer(&self, peer: Arc<PeerSession>) -> AlvioResult<()> {
        let _ = self.join_peer_with_auto_host(peer, false)?;
        Ok(())
    }

    /// Remove a peer from this room.
    pub fn leave_peer(&self, peer_id: &PeerId, reason: &str) -> Option<Arc<PeerSession>> {
        if let Some((_, peer)) = self.peers.remove(peer_id) {
            peer.set_active_room(None);
            info!(room = %self.id, peer = %peer_id, reason = %reason, "Peer left room");

            let tracks_to_remove: Vec<TrackId> = self
                .tracks
                .iter()
                .filter(|entry| entry.value().peer_id == *peer_id)
                .map(|entry| entry.key().clone())
                .collect();

            for track_id in tracks_to_remove {
                self.unpublish_track(&track_id);
            }

            if self.spotlight_peer_id.read().as_ref() == Some(peer_id) {
                *self.spotlight_peer_id.write() = None;
                self.broadcast(
                    None,
                    SignalMessage::SpotlightUpdated {
                        peer_id: None,
                        by_peer_id: peer_id.clone(),
                    },
                );
            }

            self.broadcast(
                None,
                SignalMessage::PeerLeft {
                    peer_id: peer_id.clone(),
                    reason: reason.to_string(),
                },
            );

            Some(peer)
        } else {
            None
        }
    }

    /// Register a new track publication in this room.
    pub fn publish_track(&self, track: TrackInfo) {
        self.tracks.insert(track.id.clone(), track.clone());
        let publisher_id = track.peer_id.clone();
        self.broadcast(Some(&publisher_id), SignalMessage::TrackPublished { track });
    }

    /// Remove a published track from this room.
    pub fn unpublish_track(&self, track_id: &TrackId) -> Option<TrackInfo> {
        if let Some((_, track)) = self.tracks.remove(track_id) {
            self.broadcast(
                Some(&track.peer_id),
                SignalMessage::TrackUnpublished {
                    track_id: track_id.clone(),
                },
            );
            Some(track)
        } else {
            None
        }
    }

    /// Broadcasts a message to peers in this room, optionally excluding sender.
    pub fn broadcast(&self, exclude_peer_id: Option<&PeerId>, msg: SignalMessage) {
        let envelope = SignalEnvelope::new(msg);
        for entry in self.peers.iter() {
            if let Some(excluded) = exclude_peer_id {
                if entry.key() == excluded {
                    continue;
                }
            }
            let _ = entry.value().tx.try_send(envelope.clone());
        }
    }

    /// Sends a direct data message to targeted peers.
    pub fn send_direct_data(
        &self,
        source_peer_id: &PeerId,
        destination_peer_ids: &[PeerId],
        payload: &str,
    ) {
        let msg = SignalMessage::DataReceived {
            source_peer_id: source_peer_id.clone(),
            payload: payload.to_string(),
        };
        let envelope = SignalEnvelope::new(msg);

        if destination_peer_ids.is_empty() {
            for entry in self.peers.iter() {
                if entry.key() != source_peer_id {
                    let _ = entry.value().tx.try_send(envelope.clone());
                }
            }
        } else {
            for dest in destination_peer_ids {
                if let Some(peer) = self.peers.get(dest) {
                    let _ = peer.tx.try_send(envelope.clone());
                }
            }
        }
    }

    /// Current snapshot of peers and active tracks.
    pub fn get_snapshot(&self) -> (Vec<PeerInfo>, Vec<TrackInfo>) {
        let peers = self.peers.iter().map(|e| e.value().info()).collect();
        let tracks = self.tracks.iter().map(|e| e.value().clone()).collect();
        (peers, tracks)
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Global in-memory Room Registry (Zero Mandatory Database).
#[derive(Clone)]
pub struct RoomRegistry {
    rooms: Arc<DashMap<RoomId, Arc<RoomSession>>>,
    max_peers_per_room: usize,
}

impl RoomRegistry {
    pub fn new(max_peers_per_room: usize) -> Self {
        Self {
            rooms: Arc::new(DashMap::new()),
            max_peers_per_room,
        }
    }

    /// Gets existing room or creates a new one in-memory.
    pub fn get_or_create(&self, room_id: &RoomId) -> Arc<RoomSession> {
        self.rooms
            .entry(room_id.clone())
            .or_insert_with(|| {
                debug!(room = %room_id, "Creating new in-memory room session");
                Arc::new(RoomSession::new(room_id.clone(), self.max_peers_per_room))
            })
            .clone()
    }

    /// Gets existing breakout room or creates a new one linked to `parent_id`.
    pub fn get_or_create_breakout(
        &self,
        parent_id: &RoomId,
        breakout_id: &RoomId,
        name: &str,
    ) -> Arc<RoomSession> {
        let room = self.get_or_create(breakout_id);
        *room.parent_room_id.write() = Some(parent_id.clone());
        if let Some(parent) = self.get(parent_id) {
            parent
                .breakout_rooms
                .insert(breakout_id.clone(), name.to_string());
        }
        room
    }

    /// Lists active breakout rooms associated with `parent_room` along with live peer counts.
    pub fn list_breakout_infos(&self, parent_room: &RoomSession) -> Vec<BreakoutRoomInfo> {
        let mut out: Vec<BreakoutRoomInfo> = parent_room
            .breakout_rooms
            .iter()
            .map(|entry| {
                let peer_count = self.get(entry.key()).map_or(0, |room| room.peers.len());
                BreakoutRoomInfo {
                    room_id: entry.key().clone(),
                    name: entry.value().clone(),
                    parent_room_id: parent_room.id.clone(),
                    peer_count,
                }
            })
            .collect();
        out.sort_unstable_by(|a, b| a.room_id.as_str().cmp(b.room_id.as_str()));
        out
    }

    /// Lists all active in-memory rooms.
    pub fn list_rooms(&self) -> Vec<Arc<RoomSession>> {
        self.rooms.iter().map(|e| Arc::clone(e.value())).collect()
    }

    /// Finds an existing room if active.
    pub fn get(&self, room_id: &RoomId) -> Option<Arc<RoomSession>> {
        self.rooms.get(room_id).map(|r| r.clone())
    }

    /// Cleans up empty rooms (including empty parents whose breakout sub-rooms are all empty).
    pub fn purge_empty_rooms(&self) -> usize {
        let mut purged = 0;
        let to_check: Vec<(RoomId, Arc<RoomSession>)> = self
            .rooms
            .iter()
            .map(|e| (e.key().clone(), Arc::clone(e.value())))
            .collect();

        for (id, room) in &to_check {
            if room.is_empty() && room.waiting_peers.is_empty() && room.breakout_rooms.is_empty() {
                if self
                    .rooms
                    .remove_if(id, |_, r| {
                        r.is_empty() && r.waiting_peers.is_empty() && r.breakout_rooms.is_empty()
                    })
                    .is_some()
                {
                    purged += 1;
                }
            } else if room.is_empty() && room.waiting_peers.is_empty() {
                let any_bo_occupied = room
                    .breakout_rooms
                    .iter()
                    .any(|e| self.rooms.get(e.key()).is_some_and(|b| !b.is_empty()));
                if !any_bo_occupied {
                    let bo_ids: Vec<RoomId> = room
                        .breakout_rooms
                        .iter()
                        .map(|e| e.key().clone())
                        .collect();
                    for bo_id in bo_ids {
                        room.breakout_rooms.remove(&bo_id);
                        self.rooms.remove_if(&bo_id, |_, b| b.is_empty());
                    }
                    if self
                        .rooms
                        .remove_if(id, |_, r| {
                            r.is_empty()
                                && r.waiting_peers.is_empty()
                                && r.breakout_rooms.is_empty()
                        })
                        .is_some()
                    {
                        purged += 1;
                    }
                }
            }
        }
        purged
    }

    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }
}
