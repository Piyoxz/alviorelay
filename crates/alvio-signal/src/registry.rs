use alvio_core::{AlvioError, AlvioResult, PeerId, RoomId, TrackId};
use alvio_protocol::{
    BreakoutRoomInfo, PeerInfo, PeerRole, SignalEnvelope, SignalMessage, TrackInfo, WhiteboardOp,
};
use dashmap::DashMap;
use parking_lot::{Mutex, RwLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{debug, info};

const MAX_WHITEBOARD_OPS: usize = 500;

/// Represents an active connected client peer in a Room.
pub struct PeerSession {
    pub id: PeerId,
    pub name: String,
    pub metadata: Option<String>,
    pub tx: UnboundedSender<SignalEnvelope>,
    pub role: RwLock<PeerRole>,
}

impl PeerSession {
    pub fn new(
        id: PeerId,
        name: String,
        metadata: Option<String>,
        tx: UnboundedSender<SignalEnvelope>,
    ) -> Self {
        Self::with_role(id, name, metadata, tx, PeerRole::Participant)
    }

    pub fn with_role(
        id: PeerId,
        name: String,
        metadata: Option<String>,
        tx: UnboundedSender<SignalEnvelope>,
        role: PeerRole,
    ) -> Self {
        Self {
            id,
            name,
            metadata,
            tx,
            role: RwLock::new(role),
        }
    }

    pub fn role(&self) -> PeerRole {
        *self.role.read()
    }

    pub fn set_role(&self, role: PeerRole) {
        *self.role.write() = role;
    }

    /// Sends a signaling message to this peer.
    pub fn send(&self, msg: SignalMessage) -> bool {
        let envelope = SignalEnvelope::new(msg);
        self.tx.send(envelope).is_ok()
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
    pub parent_room_id: RwLock<Option<RoomId>>,
    pub waiting_peers: DashMap<PeerId, Arc<PeerSession>>,
    pub breakout_rooms: DashMap<RoomId, String>,
    whiteboard_ops: Mutex<Vec<WhiteboardOp>>,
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
            parent_room_id: RwLock::new(None),
            waiting_peers: DashMap::new(),
            breakout_rooms: DashMap::new(),
            whiteboard_ops: Mutex::new(Vec::new()),
        }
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
                let _ = entry.value().tx.send(envelope.clone());
            }
        }
    }

    pub fn kick_peer(&self, peer_id: &PeerId, reason: &str) -> Option<Arc<PeerSession>> {
        let peer = self.leave_peer(peer_id, reason)?;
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
                    let _ = entry.value().tx.send(envelope.clone());
                }
            }
        } else {
            for dest in destination_peer_ids {
                if let Some(peer) = self.peers.get(dest) {
                    let _ = peer.tx.send(envelope.clone());
                }
            }
        }
    }

    /// Records a collaborative whiteboard operation in room history (capped at 500 ops).
    ///
    /// Returns `true` when the operation should be broadcast to peers.
    pub fn record_whiteboard_op(&self, op: WhiteboardOp) -> bool {
        match op.kind.as_str() {
            "cursor" => true,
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

    /// Add a peer to this room.
    pub fn join_peer(&self, peer: Arc<PeerSession>) -> AlvioResult<()> {
        if self.peers.len() >= self.max_peers {
            return Err(AlvioError::RoomFull(self.id.clone()));
        }

        let info = peer.info();
        self.peers.insert(peer.id.clone(), peer);

        let sender_id = info.id.clone();
        self.broadcast(Some(&sender_id), SignalMessage::PeerJoined { peer: info });

        Ok(())
    }

    /// Remove a peer from this room.
    pub fn leave_peer(&self, peer_id: &PeerId, reason: &str) -> Option<Arc<PeerSession>> {
        if let Some((_, peer)) = self.peers.remove(peer_id) {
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
            let _ = entry.value().tx.send(envelope.clone());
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
                    let _ = entry.value().tx.send(envelope.clone());
                }
            }
        } else {
            for dest in destination_peer_ids {
                if let Some(peer) = self.peers.get(dest) {
                    let _ = peer.tx.send(envelope.clone());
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

    /// Finds an existing room if active.
    pub fn get(&self, room_id: &RoomId) -> Option<Arc<RoomSession>> {
        self.rooms.get(room_id).map(|r| r.clone())
    }

    /// Cleans up empty rooms to free memory.
    pub fn purge_empty_rooms(&self) -> usize {
        let mut purged = 0;
        self.rooms.retain(|id, room| {
            if room.is_empty() && room.waiting_peers.is_empty() && room.breakout_rooms.is_empty() {
                debug!(room = %id, "Purging empty in-memory room");
                purged += 1;
                false
            } else {
                true
            }
        });
        purged
    }

    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }
}
