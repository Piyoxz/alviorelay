use alvio_core::{PeerId, RoomId, StreamKind, StreamLayer, TrackId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CURRENT_PROTOCOL_VERSION: u8 = 1;

/// Standard versioned envelope for all signaling communication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalEnvelope {
    pub version: u8,
    pub id: String,
    #[serde(flatten)]
    pub body: SignalMessage,
}

impl SignalEnvelope {
    pub fn new(body: SignalMessage) -> Self {
        Self {
            version: CURRENT_PROTOCOL_VERSION,
            id: format!("msg_{}", Uuid::new_v4().simple()),
            body,
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Role assigned to a participant for moderation, lobby, and breakout room control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerRole {
    Host,
    Moderator,
    #[default]
    Participant,
    Viewer,
}

impl PeerRole {
    /// Returns `true` for roles permitted to moderate rooms, lobbies, and breakouts.
    pub const fn can_moderate(self) -> bool {
        matches!(self, Self::Host | Self::Moderator)
    }

    /// Returns `true` for roles permitted to publish media, chat, and whiteboard updates.
    pub const fn can_publish(self) -> bool {
        !matches!(self, Self::Viewer)
    }
}

/// Metadata information about a connected Peer in a Room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: PeerId,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<String>,
    #[serde(default)]
    pub role: PeerRole,
}

/// Metadata describing an active breakout room linked to a parent meeting room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakoutRoomInfo {
    pub room_id: RoomId,
    pub name: String,
    pub parent_room_id: RoomId,
    pub peer_count: usize,
}

/// Collaborative whiteboard drawing or control operation synced across peers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhiteboardOp {
    pub id: String,
    pub peer_id: PeerId,
    pub kind: String,
    pub payload: serde_json::Value,
    pub timestamp_ms: u64,
}

/// Single option inside a live meeting poll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOptionInfo {
    pub index: usize,
    pub label: String,
    pub votes: usize,
}

/// Live meeting poll state broadcast to room participants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollInfo {
    pub id: String,
    pub question: String,
    pub options: Vec<PollOptionInfo>,
    pub created_by_peer_id: PeerId,
    pub created_by_name: String,
    pub closed: bool,
    pub total_votes: usize,
    pub created_at_ms: u64,
}

/// Pinned chat announcement displayed persistently to all room participants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedMessageInfo {
    pub text: String,
    pub pinned_by_peer_id: PeerId,
    pub pinned_by_name: String,
    pub timestamp_ms: u64,
}

/// Metadata information about an active media track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    pub id: TrackId,
    pub peer_id: PeerId,
    pub kind: StreamKind,
    pub source: String,
    pub layers: Vec<StreamLayer>,
}

/// Active speaker snapshot broadcast to room participants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSpeakerInfo {
    pub peer_id: PeerId,
    pub level_dbov: u8,
    pub speaking: bool,
}

/// Typed signaling messages exchanged between Client and Server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum SignalMessage {
    /// Initial client handshake with optional auth token.
    Connect {
        #[serde(skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        client_version: String,
    },
    /// Request to join a specific room.
    Join {
        room_id: RoomId,
        peer_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        metadata: Option<String>,
    },
    /// WebRTC SDP Offer from client.
    Offer { sdp: String },
    /// WebRTC SDP Answer from client.
    Answer { sdp: String },
    /// Trickle ICE candidate from client.
    Candidate {
        candidate: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sdp_mid: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sdp_mline_index: Option<u32>,
    },
    /// Publish a local media track (camera, mic, screenshare).
    PublishTrack {
        kind: StreamKind,
        source: String,
        layers: Vec<StreamLayer>,
    },
    /// Unpublish a previously published media track.
    UnpublishTrack { track_id: TrackId },
    /// Subscribe to a remote peer's media track.
    Subscribe {
        track_id: TrackId,
        #[serde(skip_serializing_if = "Option::is_none")]
        preferred_layer: Option<StreamLayer>,
    },
    /// Select or change target layer for a subscribed simulcast track.
    LayerSelect {
        track_id: TrackId,
        layer: StreamLayer,
    },
    /// Send application data message to other peers.
    DataMessage {
        destination_peer_ids: Vec<PeerId>,
        payload: String,
        reliable: bool,
    },
    /// Live closed-caption / subtitle segment from a speaking peer.
    Caption {
        text: String,
        language: String,
        is_final: bool,
    },
    /// Moderator action: remove a peer from the room.
    KickPeer {
        target_peer_id: PeerId,
        #[serde(default)]
        reason: Option<String>,
    },
    /// Moderator action: ask a peer to mute an audio or video track.
    MutePeer {
        target_peer_id: PeerId,
        kind: StreamKind,
    },
    /// Moderator action: lock or unlock room entry for non-moderators.
    SetRoomLock { locked: bool },
    /// Moderator action: enable or disable waiting room lobby gating.
    SetLobbyEnabled { enabled: bool },
    /// Moderator action: admit a waiting peer from the lobby into the room.
    ApproveWaitingPeer { target_peer_id: PeerId },
    /// Moderator action: reject a waiting peer from the lobby.
    RejectWaitingPeer {
        target_peer_id: PeerId,
        #[serde(default)]
        reason: Option<String>,
    },
    /// Host action: update another peer's role.
    UpdatePeerRole {
        target_peer_id: PeerId,
        role: PeerRole,
    },
    /// Moderator action: create breakout sub-rooms under the current room.
    CreateBreakoutRooms { names: Vec<String> },
    /// Moderator action: instruct a peer to move into a breakout room.
    AssignBreakoutPeer {
        target_peer_id: PeerId,
        breakout_room_id: RoomId,
    },
    /// Moderator action: send an announcement to all active breakout rooms.
    BroadcastToBreakouts { message: String },
    /// Moderator action: close all breakout rooms and recall peers to the parent room.
    CloseBreakoutRooms,
    /// Zero-knowledge end-to-end encrypted message relay (server never inspects plaintext).
    EncryptedMessage {
        destination_peer_ids: Vec<PeerId>,
        key_id: String,
        iv_b64: String,
        ciphertext_b64: String,
        #[serde(default)]
        sender_pub_key_b64: Option<String>,
    },
    /// Broadcast a peer's public E2EE key identifier and encoded key material.
    E2eeKeyAnnounce {
        key_id: String,
        public_key_b64: String,
    },
    /// Push a collaborative whiteboard operation to peers and room history.
    WhiteboardUpdate {
        op_id: String,
        kind: String,
        payload: serde_json::Value,
    },
    /// Request the current collaborative whiteboard operation snapshot.
    WhiteboardSyncRequest,
    /// Create a live room poll.
    CreatePoll {
        question: String,
        options: Vec<String>,
    },
    /// Cast or change a vote on an open poll.
    VotePoll {
        poll_id: String,
        option_index: usize,
    },
    /// Close an active poll (host/moderator or poll creator).
    ClosePoll { poll_id: String },
    /// Request a snapshot of all polls in the current room.
    PollsSyncRequest,
    /// Pin or clear the active spotlight peer (host/moderator).
    SetSpotlight { peer_id: Option<PeerId> },
    /// Pin an announcement message visible to all participants (host/moderator).
    PinMessage { text: String },
    /// Clear the currently pinned announcement message (host/moderator).
    UnpinMessage,
    /// Send a message from a moderator to waiting lobby peer(s).
    SendLobbyMessage {
        #[serde(default)]
        target_peer_id: Option<PeerId>,
        text: String,
    },
    /// Voluntarily leave the room.
    Leave,
    /// Heartbeat keepalive ping.
    Ping,

    /// Handshake acknowledgment with assigned PeerId.
    Ack { peer_id: PeerId, node_id: String },
    /// Notification of successful room join with snapshot of existing state.
    RoomJoined {
        room_id: RoomId,
        self_peer_id: PeerId,
        peers: Vec<PeerInfo>,
        active_tracks: Vec<TrackInfo>,
    },
    /// Broadcast that a new peer has joined the room.
    PeerJoined { peer: PeerInfo },
    /// Broadcast that a peer has left the room.
    PeerLeft { peer_id: PeerId, reason: String },
    /// Server-generated SDP Offer (for subscriptions / renegotiation).
    RemoteOffer { sdp: String },
    /// Server response SDP Answer to a client offer.
    RemoteAnswer { sdp: String },
    /// Server-generated ICE Candidate.
    RemoteCandidate {
        candidate: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sdp_mid: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sdp_mline_index: Option<u32>,
    },
    /// Broadcast that a peer published a new track.
    TrackPublished { track: TrackInfo },
    /// Broadcast that a track was removed.
    TrackUnpublished { track_id: TrackId },
    /// Incoming data message routed from another peer.
    DataReceived {
        source_peer_id: PeerId,
        payload: String,
    },
    /// Active speaker levels changed within the room.
    ActiveSpeakersChanged { speakers: Vec<ActiveSpeakerInfo> },
    /// Broadcast closed-caption / subtitle segment to room participants.
    CaptionReceived {
        peer_id: PeerId,
        peer_name: String,
        text: String,
        language: String,
        is_final: bool,
        timestamp_ms: u64,
    },
    /// Notification sent to a peer removed by a host/moderator.
    PeerKicked { reason: String },
    /// Polite mute request issued by a host/moderator.
    MuteRequested {
        by_peer_id: PeerId,
        kind: StreamKind,
    },
    /// Room lock and lobby toggle state update.
    RoomStateUpdated { locked: bool, lobby_enabled: bool },
    /// Sent to a peer placed in the waiting room lobby.
    WaitingInLobby { room_id: RoomId, message: String },
    /// Sent to room moderators when a new peer enters the lobby.
    LobbyPeerWaiting { peer: PeerInfo },
    /// Sent to a waiting peer rejected by a moderator.
    LobbyRejected { room_id: RoomId, reason: String },
    /// Broadcast when a participant's role changes.
    PeerRoleUpdated { peer_id: PeerId, role: PeerRole },
    /// Broadcast when breakout rooms under a parent room change.
    BreakoutRoomsUpdated {
        parent_room_id: RoomId,
        rooms: Vec<BreakoutRoomInfo>,
    },
    /// Server instruction directing a client to transition rooms (e.g. breakout move/recall).
    MoveToRoom {
        target_room_id: RoomId,
        room_name: String,
        reason: String,
    },
    /// Announcement broadcast from the parent room host into breakout rooms.
    BreakoutAnnouncement {
        from_peer_name: String,
        message: String,
    },
    /// Zero-knowledge encrypted message delivered untouched from sender.
    EncryptedMessageReceived {
        source_peer_id: PeerId,
        source_peer_name: String,
        key_id: String,
        iv_b64: String,
        ciphertext_b64: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sender_pub_key_b64: Option<String>,
        timestamp_ms: u64,
    },
    /// Broadcast peer public E2EE key announcement.
    E2eeKeyAnnounced {
        peer_id: PeerId,
        key_id: String,
        public_key_b64: String,
    },
    /// Real-time collaborative whiteboard operation broadcast.
    WhiteboardEvent { op: WhiteboardOp },
    /// Snapshot of recent collaborative whiteboard operations for late joiners.
    WhiteboardSnapshot { ops: Vec<WhiteboardOp> },
    /// Broadcast when a new live poll is created.
    PollCreated { poll: PollInfo },
    /// Broadcast when poll votes change.
    PollUpdated { poll: PollInfo },
    /// Broadcast when a poll is closed.
    PollClosed { poll_id: String },
    /// Snapshot of room polls returned on sync request or join.
    PollsSnapshot { polls: Vec<PollInfo> },
    /// Broadcast when the host changes the spotlighted peer.
    SpotlightUpdated {
        peer_id: Option<PeerId>,
        by_peer_id: PeerId,
    },
    /// Broadcast when a pinned announcement is updated or cleared.
    PinnedMessageUpdated { message: Option<PinnedMessageInfo> },
    /// Delivered to waiting lobby peer(s) from a moderator.
    LobbyMessageReceived {
        from_peer_name: String,
        text: String,
        timestamp_ms: u64,
    },
    /// Error notification sent to the client.
    Error { code: String, message: String },
    /// Heartbeat keepalive pong.
    Pong,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_envelope_serialization_roundtrip() {
        let msg = SignalMessage::Join {
            room_id: RoomId::from("conf-room-1"),
            peer_name: "Alice".to_string(),
            metadata: Some("{\"role\":\"host\"}".to_string()),
        };

        let env = SignalEnvelope::new(msg.clone());
        assert_eq!(env.version, CURRENT_PROTOCOL_VERSION);
        assert!(env.id.starts_with("msg_"));

        let json = env.to_json().expect("Serialization should succeed");
        assert!(json.contains("\"type\":\"join\""));
        assert!(json.contains("\"room_id\":\"conf-room-1\""));
        assert!(json.contains("\"peer_name\":\"Alice\""));

        let deserialized: SignalEnvelope =
            SignalEnvelope::from_json(&json).expect("Deserialization should succeed");
        assert_eq!(deserialized.version, env.version);
        assert_eq!(deserialized.body, msg);
    }

    #[test]
    fn test_track_published_envelope() {
        let track = TrackInfo {
            id: TrackId::from("track-video-01"),
            peer_id: PeerId::from("peer-bob"),
            kind: StreamKind::Video,
            source: "camera".to_string(),
            layers: vec![StreamLayer::Low, StreamLayer::High],
        };

        let env = SignalEnvelope::new(SignalMessage::TrackPublished {
            track: track.clone(),
        });
        let json = env.to_json().unwrap();
        assert!(json.contains("\"type\":\"track_published\""));
        assert!(json.contains("\"track-video-01\""));

        let parsed = SignalEnvelope::from_json(&json).unwrap();
        if let SignalMessage::TrackPublished {
            track: parsed_track,
        } = parsed.body
        {
            assert_eq!(parsed_track, track);
        } else {
            panic!("Expected TrackPublished variant");
        }
    }

    #[test]
    fn test_active_speakers_changed_roundtrip() {
        let env = SignalEnvelope::new(SignalMessage::ActiveSpeakersChanged {
            speakers: vec![ActiveSpeakerInfo {
                peer_id: PeerId::from("peer-alice"),
                level_dbov: 18,
                speaking: true,
            }],
        });

        let json = env.to_json().unwrap();
        assert!(json.contains("\"type\":\"active_speakers_changed\""));
        let parsed = SignalEnvelope::from_json(&json).unwrap();
        assert_eq!(parsed.body, env.body);
    }

    #[test]
    fn test_caption_message_roundtrip() {
        let send_env = SignalEnvelope::new(SignalMessage::Caption {
            text: "Halo tim, suara aman?".to_string(),
            language: "id-ID".to_string(),
            is_final: true,
        });
        let send_json = send_env.to_json().unwrap();
        assert!(send_json.contains("\"type\":\"caption\""));
        assert_eq!(
            SignalEnvelope::from_json(&send_json).unwrap().body,
            send_env.body
        );

        let recv_env = SignalEnvelope::new(SignalMessage::CaptionReceived {
            peer_id: PeerId::from("peer-alice"),
            peer_name: "Alice".to_string(),
            text: "Halo tim, suara aman?".to_string(),
            language: "id-ID".to_string(),
            is_final: true,
            timestamp_ms: 1_700_000_000_123,
        });
        let recv_json = recv_env.to_json().unwrap();
        assert!(recv_json.contains("\"type\":\"caption_received\""));
        assert_eq!(
            SignalEnvelope::from_json(&recv_json).unwrap().body,
            recv_env.body
        );
    }

    #[test]
    fn test_peer_info_backward_compat_role_default() {
        let legacy_json = r#"{"id":"p1","name":"Legacy"}"#;
        let parsed: PeerInfo = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.role, PeerRole::Participant);
        assert!(!parsed.role.can_moderate());
        assert!(PeerRole::Host.can_moderate());
        assert!(PeerRole::Moderator.can_moderate());
    }

    #[test]
    fn test_full_meeting_suite_envelopes_roundtrip() {
        let messages = vec![
            SignalMessage::CreateBreakoutRooms {
                names: vec!["Kelompok A".to_string(), "Kelompok B".to_string()],
            },
            SignalMessage::BreakoutRoomsUpdated {
                parent_room_id: RoomId::from("main"),
                rooms: vec![BreakoutRoomInfo {
                    room_id: RoomId::from("main__bo_1"),
                    name: "Kelompok A".to_string(),
                    parent_room_id: RoomId::from("main"),
                    peer_count: 2,
                }],
            },
            SignalMessage::EncryptedMessage {
                destination_peer_ids: vec![],
                key_id: "k1234567".to_string(),
                iv_b64: "AQID".to_string(),
                ciphertext_b64: "BAUG".to_string(),
                sender_pub_key_b64: None,
            },
            SignalMessage::WhiteboardUpdate {
                op_id: "op_1".to_string(),
                kind: "stroke".to_string(),
                payload: serde_json::json!({"color":"#00e5ff","points":[[0,0],[10,20]]}),
            },
            SignalMessage::WhiteboardSnapshot {
                ops: vec![WhiteboardOp {
                    id: "op_1".to_string(),
                    peer_id: PeerId::from("alice"),
                    kind: "stroke".to_string(),
                    payload: serde_json::json!({"width":3}),
                    timestamp_ms: 12345,
                }],
            },
            SignalMessage::SetLobbyEnabled { enabled: true },
            SignalMessage::KickPeer {
                target_peer_id: PeerId::from("bob"),
                reason: Some("spam".to_string()),
            },
        ];

        for msg in messages {
            let env = SignalEnvelope::new(msg.clone());
            let json = env.to_json().unwrap();
            let parsed = SignalEnvelope::from_json(&json).unwrap();
            assert_eq!(parsed.body, msg);
        }
    }
}
