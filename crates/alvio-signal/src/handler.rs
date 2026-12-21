use crate::auth::{AuthVerifier, VerifiedIdentity};
use crate::bridge::MediaBridge;
use crate::registry::{PeerSession, RoomRegistry, RoomSession};
use alvio_core::{PeerId, RoomId, TrackId};
use alvio_protocol::{PeerRole, SignalEnvelope, SignalMessage, TrackInfo, WhiteboardOp};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Query, State, WebSocketUpgrade,
    },
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

const MAX_BREAKOUT_ROOMS: usize = 20;
const MAX_ENCRYPTED_CIPHERTEXT_LEN: usize = 65_536;
const MAX_ANNOUNCEMENT_LEN: usize = 500;

#[derive(Clone)]
pub struct SignalState {
    pub registry: RoomRegistry,
    pub node_id: String,
    pub media_bridge: Option<Arc<dyn MediaBridge>>,
    pub auth: Arc<AuthVerifier>,
}

#[derive(Debug, Default, Deserialize)]
pub struct WsAuthQuery {
    pub token: Option<String>,
}

/// Upgrades HTTP request to WebSocket signaling connection.
pub async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    Query(query): Query<WsAuthQuery>,
    State(state): State<SignalState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state, query.token))
}

async fn handle_socket(socket: WebSocket, state: SignalState, query_token: Option<String>) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<SignalEnvelope>();

    let peer_id = PeerId::new(format!("peer_{}", Uuid::new_v4().simple()));
    info!(peer = %peer_id, "New signaling WebSocket connection established");

    let ack_env = SignalEnvelope::new(SignalMessage::Ack {
        peer_id: peer_id.clone(),
        node_id: state.node_id.clone(),
    });
    if let Ok(json) = ack_env.to_json() {
        let _ = ws_sender.send(Message::Text(json.into())).await;
    }

    let outbound_peer_id = peer_id.clone();
    let outbound_task = tokio::spawn(async move {
        while let Some(envelope) = rx.recv().await {
            match envelope.to_json() {
                Ok(json) => {
                    if ws_sender.send(Message::Text(json.into())).await.is_err() {
                        debug!(peer = %outbound_peer_id, "Failed to send WS message, client disconnected");
                        break;
                    }
                }
                Err(e) => {
                    error!(peer = %outbound_peer_id, error = %e, "Failed to serialize signaling envelope");
                }
            }
        }
    });

    let mut current_room: Option<Arc<RoomSession>> = None;
    let mut current_room_id: Option<RoomId> = None;
    let mut waiting_room: Option<Arc<RoomSession>> = None;
    let mut peer_name = "Anonymous".to_string();
    let mut auth_identity: Option<VerifiedIdentity> = if let Some(ref tok) = query_token {
        match state.auth.verify_token(Some(tok)) {
            Ok(id) => Some(id),
            Err(e) => {
                warn!(peer = %peer_id, error = %e, "Invalid WebSocket query token");
                None
            }
        }
    } else {
        None
    };

    while let Some(msg_result) = ws_receiver.next().await {
        match msg_result {
            Ok(Message::Text(text)) => match SignalEnvelope::from_json(&text) {
                Ok(envelope) => {
                    handle_client_message(
                        &peer_id,
                        &mut peer_name,
                        &envelope.body,
                        &tx,
                        &state,
                        &mut current_room,
                        &mut current_room_id,
                        &mut waiting_room,
                        &mut auth_identity,
                    )
                    .await;
                }
                Err(e) => {
                    warn!(peer = %peer_id, error = %e, "Invalid JSON received from client");
                    let _ = tx.send(SignalEnvelope::new(SignalMessage::Error {
                        code: "INVALID_JSON".to_string(),
                        message: format!("Malformed signaling payload: {e}"),
                    }));
                }
            },
            Ok(Message::Ping(payload)) => {
                let _ = tx.send(SignalEnvelope::new(SignalMessage::Pong));
                debug!(peer = %peer_id, len = payload.len(), "Received WS Ping");
            }
            Ok(Message::Close(_)) => {
                info!(peer = %peer_id, "Client sent Close frame");
                break;
            }
            Err(e) => {
                warn!(peer = %peer_id, error = %e, "WebSocket stream error");
                break;
            }
            _ => {}
        }
    }

    if let Some(wait_room) = waiting_room.take() {
        wait_room.remove_waiting_peer(&peer_id);
    }
    if let Some(room) = current_room.take() {
        room.leave_peer(&peer_id, "disconnected");
        if room.is_empty() {
            state.registry.purge_empty_rooms();
        }
    }
    if let (Some(room_id), Some(bridge)) = (current_room_id.take(), state.media_bridge.as_ref()) {
        bridge.on_peer_left_reason(&room_id, &peer_id, "disconnected");
    }

    outbound_task.abort();
    info!(peer = %peer_id, "Signaling connection cleanly terminated");
}

fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn peer_role_in_room(
    peer_id: &PeerId,
    room: &RoomSession,
    auth_identity: &Option<VerifiedIdentity>,
) -> Option<PeerRole> {
    if let Some(session) = room.peers.get(peer_id) {
        return Some(session.value().role());
    }
    auth_identity.as_ref().map(|id| id.role)
}

fn send_error(tx: &mpsc::UnboundedSender<SignalEnvelope>, code: &str, message: impl Into<String>) {
    let _ = tx.send(SignalEnvelope::new(SignalMessage::Error {
        code: code.to_string(),
        message: message.into(),
    }));
}

#[allow(clippy::too_many_arguments)]
async fn handle_client_message(
    peer_id: &PeerId,
    peer_name: &mut String,
    message: &SignalMessage,
    tx: &mpsc::UnboundedSender<SignalEnvelope>,
    state: &SignalState,
    current_room: &mut Option<Arc<RoomSession>>,
    current_room_id: &mut Option<RoomId>,
    waiting_room: &mut Option<Arc<RoomSession>>,
    auth_identity: &mut Option<VerifiedIdentity>,
) {
    match message {
        SignalMessage::Connect { token, .. } => {
            debug!(peer = %peer_id, "Received Connect handshake message");
            if token.is_some() || state.auth.is_required() {
                match state.auth.verify_token(token.as_deref()) {
                    Ok(identity) => *auth_identity = Some(identity),
                    Err(e) => {
                        warn!(peer = %peer_id, error = %e, "Connect authentication failed");
                        send_error(tx, "UNAUTHORIZED", e.to_string());
                    }
                }
            }
        }
        SignalMessage::Join {
            room_id,
            peer_name: name,
            metadata,
        } => {
            if state.auth.is_required() {
                let Some(ref identity) = auth_identity else {
                    send_error(tx, "UNAUTHORIZED", "Valid authentication token is required");
                    return;
                };
                if let Some(ref allowed) = identity.allowed_room {
                    // Allow moving into breakout sub-rooms belonging to the allowed parent room.
                    let breakout_prefix = format!("{allowed}__bo_");
                    if room_id.as_str() != allowed
                        && !room_id.as_str().starts_with(&breakout_prefix)
                    {
                        send_error(
                            tx,
                            "FORBIDDEN_ROOM",
                            format!("Token is not permitted to join room '{room_id}'"),
                        );
                        return;
                    }
                }
            }

            // If this socket was waiting in a previous lobby, clear it first.
            if let Some(prev_wait) = waiting_room.take() {
                prev_wait.remove_waiting_peer(peer_id);
            }

            // Seamlessly switch rooms (e.g., Main <-> Breakout) over the same WebSocket.
            if let Some(prev_room) = current_room.take() {
                prev_room.leave_peer(peer_id, "room_switch");
                if let (Some(prev_id), Some(bridge)) =
                    (current_room_id.take(), state.media_bridge.as_ref())
                {
                    bridge.on_peer_left_reason(&prev_id, peer_id, "room_switch");
                }
                if prev_room.is_empty() {
                    state.registry.purge_empty_rooms();
                }
            }

            *peer_name = name.clone();
            let room = state.registry.get_or_create(room_id);

            let mut assigned_role = auth_identity
                .as_ref()
                .map(|id| id.role)
                .unwrap_or(PeerRole::Participant);
            if !state.auth.is_required() && !room.has_host() {
                assigned_role = PeerRole::Host;
            }

            if room.is_locked() && !assigned_role.can_moderate() {
                send_error(
                    tx,
                    "ROOM_LOCKED",
                    format!("Room '{room_id}' is currently locked"),
                );
                return;
            }

            let peer_session = Arc::new(PeerSession::with_role(
                peer_id.clone(),
                name.clone(),
                metadata.clone(),
                tx.clone(),
                assigned_role,
            ));

            if room.is_lobby_enabled() && !assigned_role.can_moderate() {
                let info = peer_session.info();
                room.enqueue_waiting_peer(peer_session);
                *waiting_room = Some(Arc::clone(&room));
                let _ = tx.send(SignalEnvelope::new(SignalMessage::WaitingInLobby {
                    room_id: room_id.clone(),
                    message: "Waiting for host approval to join the room".to_string(),
                }));
                room.send_to_moderators(SignalMessage::LobbyPeerWaiting { peer: info });
                return;
            }

            match room.join_peer(peer_session) {
                Ok(()) => {
                    info!(peer = %peer_id, name = %name, room = %room_id, role = ?assigned_role, "Peer joined room successfully");
                    let (peers, active_tracks) = room.get_snapshot();

                    let _ = tx.send(SignalEnvelope::new(SignalMessage::RoomJoined {
                        room_id: room_id.clone(),
                        self_peer_id: peer_id.clone(),
                        peers,
                        active_tracks,
                    }));

                    let _ = tx.send(SignalEnvelope::new(SignalMessage::RoomStateUpdated {
                        locked: room.is_locked(),
                        lobby_enabled: room.is_lobby_enabled(),
                    }));

                    if !room.breakout_rooms.is_empty() {
                        let _ = tx.send(SignalEnvelope::new(SignalMessage::BreakoutRoomsUpdated {
                            parent_room_id: room_id.clone(),
                            rooms: state.registry.list_breakout_infos(&room),
                        }));
                    }

                    if let Some(bridge) = state.media_bridge.as_ref() {
                        bridge.on_peer_joined_info(room_id, peer_id, name, metadata.as_deref());
                    }

                    *current_room = Some(room);
                    *current_room_id = Some(room_id.clone());
                }
                Err(e) => {
                    warn!(peer = %peer_id, room = %room_id, error = %e, "Failed to join room");
                    send_error(tx, e.code(), e.to_string());
                }
            }
        }
        SignalMessage::PublishTrack {
            kind,
            source,
            layers,
        } => {
            if let Some(room) = current_room.as_ref() {
                let track_id = TrackId::new(format!("trk_{}", Uuid::new_v4().simple()));
                let track = TrackInfo {
                    id: track_id.clone(),
                    peer_id: peer_id.clone(),
                    kind: *kind,
                    source: source.clone(),
                    layers: layers.clone(),
                };

                room.publish_track(track.clone());
                if let (Some(bridge), Some(room_id)) =
                    (state.media_bridge.as_ref(), current_room_id.as_ref())
                {
                    bridge.on_track_published(room_id, peer_id, &track);
                }

                let _ = tx.send(SignalEnvelope::new(SignalMessage::TrackPublished { track }));
                info!(peer = %peer_id, track = %track_id, kind = %kind, "Track published");
            } else {
                let _ = tx.send(SignalEnvelope::new(SignalMessage::Error {
                    code: "NOT_IN_ROOM".to_string(),
                    message: "Cannot publish track when not in a room".to_string(),
                }));
            }
        }
        SignalMessage::UnpublishTrack { track_id } => {
            if let Some(room) = current_room.as_ref() {
                room.unpublish_track(track_id);
                if let (Some(bridge), Some(room_id)) =
                    (state.media_bridge.as_ref(), current_room_id.as_ref())
                {
                    bridge.on_track_unpublished(room_id, peer_id, track_id);
                }
            }
        }
        SignalMessage::Subscribe {
            track_id,
            preferred_layer,
        } => {
            if let (Some(bridge), Some(room_id)) =
                (state.media_bridge.as_ref(), current_room_id.as_ref())
            {
                bridge.on_subscribe(room_id, peer_id, track_id, *preferred_layer);
            }
        }
        SignalMessage::Offer { sdp } => {
            if let Some(room) = current_room.as_ref() {
                if let (Some(bridge), Some(room_id)) =
                    (state.media_bridge.as_ref(), current_room_id.as_ref())
                {
                    match bridge.on_offer(room_id, peer_id, sdp) {
                        Ok(Some(answer_sdp)) => {
                            let _ = tx.send(SignalEnvelope::new(SignalMessage::RemoteAnswer {
                                sdp: answer_sdp,
                            }));
                        }
                        Ok(None) => {
                            room.broadcast(
                                Some(peer_id),
                                SignalMessage::RemoteOffer { sdp: sdp.clone() },
                            );
                        }
                        Err(e) => {
                            warn!(peer = %peer_id, room = %room_id, error = %e, "MediaBridge failed to handle SDP offer");
                            let _ = tx.send(SignalEnvelope::new(SignalMessage::Error {
                                code: e.code().to_string(),
                                message: e.to_string(),
                            }));
                        }
                    }
                } else {
                    room.broadcast(
                        Some(peer_id),
                        SignalMessage::RemoteOffer { sdp: sdp.clone() },
                    );
                }
            }
        }
        SignalMessage::Answer { sdp } => {
            if let Some(room) = current_room.as_ref() {
                room.broadcast(
                    Some(peer_id),
                    SignalMessage::RemoteAnswer { sdp: sdp.clone() },
                );
            }
        }
        SignalMessage::Candidate {
            candidate,
            sdp_mid,
            sdp_mline_index,
        } => {
            if let Some(room) = current_room.as_ref() {
                let consumed = if let (Some(bridge), Some(room_id)) =
                    (state.media_bridge.as_ref(), current_room_id.as_ref())
                {
                    match bridge.on_ice_candidate(
                        room_id,
                        peer_id,
                        candidate,
                        sdp_mid.as_deref(),
                        *sdp_mline_index,
                    ) {
                        Ok(handled) => handled,
                        Err(e) => {
                            debug!(peer = %peer_id, room = %room_id, error = %e, "MediaBridge ignored ICE candidate");
                            true
                        }
                    }
                } else {
                    false
                };

                if !consumed {
                    room.broadcast(
                        Some(peer_id),
                        SignalMessage::RemoteCandidate {
                            candidate: candidate.clone(),
                            sdp_mid: sdp_mid.clone(),
                            sdp_mline_index: *sdp_mline_index,
                        },
                    );
                }
            }
        }
        SignalMessage::LayerSelect { track_id, layer } => {
            if let (Some(bridge), Some(room_id)) =
                (state.media_bridge.as_ref(), current_room_id.as_ref())
            {
                bridge.on_layer_select(room_id, peer_id, track_id, *layer);
            }
        }
        SignalMessage::DataMessage {
            destination_peer_ids,
            payload,
            ..
        } => {
            if let Some(room) = current_room.as_ref() {
                room.send_direct_data(peer_id, destination_peer_ids, payload);
            }
        }
        SignalMessage::Caption {
            text,
            language,
            is_final,
        } => {
            if let Some(room) = current_room.as_ref() {
                let sanitized_text: String = text.trim().chars().take(500).collect();
                if !sanitized_text.is_empty() {
                    let trimmed_lang = language.trim();
                    let sanitized_lang: String = if trimmed_lang.is_empty() {
                        "und".to_string()
                    } else {
                        trimmed_lang.chars().take(32).collect()
                    };
                    let timestamp_ms = current_timestamp_ms();
                    room.broadcast(
                        Some(peer_id),
                        SignalMessage::CaptionReceived {
                            peer_id: peer_id.clone(),
                            peer_name: peer_name.clone(),
                            text: sanitized_text,
                            language: sanitized_lang,
                            is_final: *is_final,
                            timestamp_ms,
                        },
                    );
                }
            }
        }
        SignalMessage::KickPeer {
            target_peer_id,
            reason,
        } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot kick peer when not in a room");
                return;
            };
            let Some(role) = peer_role_in_room(peer_id, room, auth_identity) else {
                send_error(tx, "FORBIDDEN", "Not authorized to moderate this room");
                return;
            };
            if !role.can_moderate() {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let kick_reason = reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("removed_by_moderator");
            if room.kick_peer(target_peer_id, kick_reason).is_some() {
                if let (Some(room_id), Some(bridge)) =
                    (current_room_id.as_ref(), state.media_bridge.as_ref())
                {
                    bridge.on_peer_left_reason(room_id, target_peer_id, kick_reason);
                }
            }
        }
        SignalMessage::MutePeer {
            target_peer_id,
            kind,
        } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot mute peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(target) = room.peers.get(target_peer_id) {
                target.value().send(SignalMessage::MuteRequested {
                    by_peer_id: peer_id.clone(),
                    kind: *kind,
                });
            }
        }
        SignalMessage::SetRoomLock { locked } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot lock room when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            room.set_locked(*locked);
            room.broadcast(
                None,
                SignalMessage::RoomStateUpdated {
                    locked: room.is_locked(),
                    lobby_enabled: room.is_lobby_enabled(),
                },
            );
        }
        SignalMessage::SetLobbyEnabled { enabled } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot update lobby when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            room.set_lobby_enabled(*enabled);
            room.broadcast(
                None,
                SignalMessage::RoomStateUpdated {
                    locked: room.is_locked(),
                    lobby_enabled: room.is_lobby_enabled(),
                },
            );
        }
        SignalMessage::ApproveWaitingPeer { target_peer_id } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot approve peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(approved) = room.take_waiting_peer(target_peer_id) {
                let approved_id = approved.id.clone();
                let approved_name = approved.name.clone();
                let approved_meta = approved.metadata.clone();
                let approved_tx = approved.tx.clone();
                match room.join_peer(approved) {
                    Ok(()) => {
                        let (peers, active_tracks) = room.get_snapshot();
                        let _ = approved_tx.send(SignalEnvelope::new(SignalMessage::RoomJoined {
                            room_id: room.id.clone(),
                            self_peer_id: approved_id.clone(),
                            peers,
                            active_tracks,
                        }));
                        let _ = approved_tx.send(SignalEnvelope::new(
                            SignalMessage::RoomStateUpdated {
                                locked: room.is_locked(),
                                lobby_enabled: room.is_lobby_enabled(),
                            },
                        ));
                        if let Some(bridge) = state.media_bridge.as_ref() {
                            bridge.on_peer_joined_info(
                                &room.id,
                                &approved_id,
                                &approved_name,
                                approved_meta.as_deref(),
                            );
                        }
                    }
                    Err(e) => {
                        send_error(&approved_tx, e.code(), e.to_string());
                    }
                }
            }
        }
        SignalMessage::RejectWaitingPeer {
            target_peer_id,
            reason,
        } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot reject peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(rejected) = room.remove_waiting_peer(target_peer_id) {
                rejected.send(SignalMessage::LobbyRejected {
                    room_id: room.id.clone(),
                    reason: reason
                        .clone()
                        .unwrap_or_else(|| "rejected_by_moderator".to_string()),
                });
            }
        }
        SignalMessage::UpdatePeerRole {
            target_peer_id,
            role,
        } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot update role when not in a room");
                return;
            };
            if peer_role_in_room(peer_id, room, auth_identity) != Some(PeerRole::Host) {
                send_error(tx, "FORBIDDEN", "Host role required to update peer roles");
                return;
            }
            if let Some(target) = room.peers.get(target_peer_id) {
                target.value().set_role(*role);
                room.broadcast(
                    None,
                    SignalMessage::PeerRoleUpdated {
                        peer_id: target_peer_id.clone(),
                        role: *role,
                    },
                );
            }
        }
        SignalMessage::CreateBreakoutRooms { names } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot create breakouts outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let room_id = room.id.clone();
            let mut idx = room.breakout_rooms.len();
            for raw_name in names.iter().take(MAX_BREAKOUT_ROOMS) {
                let name: String = raw_name.trim().chars().take(64).collect();
                if name.is_empty() || room.breakout_rooms.len() >= MAX_BREAKOUT_ROOMS {
                    continue;
                }
                idx += 1;
                let breakout_id = RoomId::new(format!("{}__bo_{idx}", room_id.as_str()));
                state
                    .registry
                    .get_or_create_breakout(&room_id, &breakout_id, &name);
            }
            let rooms = state.registry.list_breakout_infos(room);
            room.broadcast(
                None,
                SignalMessage::BreakoutRoomsUpdated {
                    parent_room_id: room_id,
                    rooms,
                },
            );
        }
        SignalMessage::AssignBreakoutPeer {
            target_peer_id,
            breakout_room_id,
        } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot assign breakout outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let Some(bo_name) = room.breakout_rooms.get(breakout_room_id).map(|v| v.clone()) else {
                send_error(tx, "BREAKOUT_NOT_FOUND", "Breakout room does not exist");
                return;
            };
            if let Some(target) = room.peers.get(target_peer_id) {
                target.value().send(SignalMessage::MoveToRoom {
                    target_room_id: breakout_room_id.clone(),
                    room_name: bo_name,
                    reason: "assigned_breakout".to_string(),
                });
            }
        }
        SignalMessage::BroadcastToBreakouts { message } => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot broadcast outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let text: String = message.trim().chars().take(MAX_ANNOUNCEMENT_LEN).collect();
            if text.is_empty() {
                return;
            }
            let bo_ids: Vec<RoomId> = room
                .breakout_rooms
                .iter()
                .map(|e| e.key().clone())
                .collect();
            for bo_id in bo_ids {
                if let Some(bo_room) = state.registry.get(&bo_id) {
                    bo_room.broadcast(
                        None,
                        SignalMessage::BreakoutAnnouncement {
                            from_peer_name: peer_name.clone(),
                            message: text.clone(),
                        },
                    );
                }
            }
        }
        SignalMessage::CloseBreakoutRooms => {
            let Some(room) = current_room.as_ref() else {
                send_error(tx, "NOT_IN_ROOM", "Cannot close breakouts outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, room, auth_identity).is_some_and(PeerRole::can_moderate)
            {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let parent_id = room.id.clone();
            let bo_ids: Vec<RoomId> = room
                .breakout_rooms
                .iter()
                .map(|e| e.key().clone())
                .collect();
            for bo_id in bo_ids {
                room.breakout_rooms.remove(&bo_id);
                if let Some(bo_room) = state.registry.get(&bo_id) {
                    bo_room.broadcast(
                        None,
                        SignalMessage::MoveToRoom {
                            target_room_id: parent_id.clone(),
                            room_name: parent_id.to_string(),
                            reason: "breakout_closed".to_string(),
                        },
                    );
                }
            }
            room.broadcast(
                None,
                SignalMessage::BreakoutRoomsUpdated {
                    parent_room_id: parent_id,
                    rooms: Vec::new(),
                },
            );
            state.registry.purge_empty_rooms();
        }
        SignalMessage::EncryptedMessage {
            destination_peer_ids,
            key_id,
            iv_b64,
            ciphertext_b64,
            sender_pub_key_b64,
        } => {
            if let Some(room) = current_room.as_ref() {
                if ciphertext_b64.len() > MAX_ENCRYPTED_CIPHERTEXT_LEN
                    || key_id.len() > 64
                    || iv_b64.len() > 128
                {
                    send_error(tx, "PAYLOAD_TOO_LARGE", "Encrypted payload exceeds limit");
                    return;
                }
                room.send_encrypted_message(
                    peer_id,
                    peer_name,
                    destination_peer_ids,
                    key_id,
                    iv_b64,
                    ciphertext_b64,
                    sender_pub_key_b64.as_deref(),
                    current_timestamp_ms(),
                );
            }
        }
        SignalMessage::E2eeKeyAnnounce {
            key_id,
            public_key_b64,
        } => {
            if let Some(room) = current_room.as_ref() {
                if key_id.len() > 64 || public_key_b64.len() > 2048 {
                    send_error(tx, "PAYLOAD_TOO_LARGE", "E2EE public key exceeds limit");
                    return;
                }
                room.broadcast(
                    Some(peer_id),
                    SignalMessage::E2eeKeyAnnounced {
                        peer_id: peer_id.clone(),
                        key_id: key_id.clone(),
                        public_key_b64: public_key_b64.clone(),
                    },
                );
            }
        }
        SignalMessage::WhiteboardUpdate {
            op_id,
            kind,
            payload,
        } => {
            if let Some(room) = current_room.as_ref() {
                let op = WhiteboardOp {
                    id: op_id.trim().chars().take(64).collect(),
                    peer_id: peer_id.clone(),
                    kind: kind.trim().chars().take(32).collect(),
                    payload: payload.clone(),
                    timestamp_ms: current_timestamp_ms(),
                };
                if room.record_whiteboard_op(op.clone()) {
                    room.broadcast(Some(peer_id), SignalMessage::WhiteboardEvent { op });
                }
            }
        }
        SignalMessage::WhiteboardSyncRequest => {
            if let Some(room) = current_room.as_ref() {
                let ops = room.whiteboard_snapshot();
                let _ = tx.send(SignalEnvelope::new(SignalMessage::WhiteboardSnapshot {
                    ops,
                }));
            }
        }
        SignalMessage::Leave => {
            if let Some(wait_room) = waiting_room.take() {
                wait_room.remove_waiting_peer(peer_id);
            }
            if let Some(room) = current_room.take() {
                room.leave_peer(peer_id, "voluntary_leave");
                if room.is_empty() {
                    state.registry.purge_empty_rooms();
                }
            }
            if let (Some(room_id), Some(bridge)) =
                (current_room_id.take(), state.media_bridge.as_ref())
            {
                bridge.on_peer_left_reason(&room_id, peer_id, "voluntary_leave");
            }
        }
        SignalMessage::Ping => {
            let _ = tx.send(SignalEnvelope::new(SignalMessage::Pong));
        }
        _ => {}
    }
}
