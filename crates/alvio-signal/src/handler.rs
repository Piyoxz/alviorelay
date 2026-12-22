use crate::auth::{AuthVerifier, VerifiedIdentity};
use crate::bridge::MediaBridge;
use crate::registry::{PeerSession, RoomRegistry, RoomSession, PEER_CHANNEL_CAPACITY};
use alvio_core::{PeerId, RoomId, TrackId};
use alvio_protocol::{
    PeerRole, PinnedMessageInfo, SignalEnvelope, SignalMessage, TrackInfo, WhiteboardOp,
};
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
const MAX_DATA_PAYLOAD_LEN: usize = 65_536;
const MAX_WHITEBOARD_PAYLOAD_LEN: usize = 32_768;
const MAX_METADATA_LEN: usize = 4_096;
const MAX_DEST_PEERS: usize = 256;
const MAX_PUB_KEY_LEN: usize = 1_024;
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
    let (tx, mut rx) = mpsc::channel::<SignalEnvelope>(PEER_CHANNEL_CAPACITY);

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

    let mut peer_session_handle: Option<Arc<PeerSession>> = None;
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
                        &mut peer_session_handle,
                        &mut auth_identity,
                    )
                    .await;
                }
                Err(e) => {
                    warn!(peer = %peer_id, error = %e, "Invalid JSON received from client");
                    send_error(
                        &tx,
                        "INVALID_JSON",
                        format!("Malformed signaling payload: {e}"),
                    );
                }
            },
            Ok(Message::Ping(payload)) => {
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

    if let Some(session) = peer_session_handle.take() {
        cleanup_peer_session(&session, &peer_id, &state, "disconnected");
    }

    outbound_task.abort();
    info!(peer = %peer_id, "Signaling connection cleanly terminated");
}

fn cleanup_peer_session(
    session: &PeerSession,
    peer_id: &PeerId,
    state: &SignalState,
    reason: &str,
) {
    if let Some(wait_room) = session.take_waiting_room() {
        wait_room.remove_waiting_peer(peer_id);
    }
    if let Some((room_id, room)) = session.active_room() {
        room.leave_peer(peer_id, reason);
        if let Some(bridge) = state.media_bridge.as_ref() {
            bridge.on_peer_left_reason(&room_id, peer_id, reason);
        }
        if room.is_empty() {
            state.registry.purge_empty_rooms();
        }
    }
}

fn active_room_for(
    peer_id: &PeerId,
    session_handle: &Option<Arc<PeerSession>>,
) -> Option<(RoomId, Arc<RoomSession>)> {
    let session = session_handle.as_ref()?;
    if session.is_kicked() {
        return None;
    }
    let (room_id, room) = session.active_room()?;
    if !room.peers.contains_key(peer_id) {
        return None;
    }
    Some((room_id, room))
}

fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn peer_role_in_room(peer_id: &PeerId, room: &RoomSession) -> Option<PeerRole> {
    room.peers
        .get(peer_id)
        .map(|session| session.value().role())
}

fn send_error(tx: &mpsc::Sender<SignalEnvelope>, code: &str, message: impl Into<String>) {
    let _ = tx.try_send(SignalEnvelope::new(SignalMessage::Error {
        code: code.to_string(),
        message: message.into(),
    }));
}

#[allow(clippy::too_many_arguments)]
async fn handle_client_message(
    peer_id: &PeerId,
    peer_name: &mut String,
    message: &SignalMessage,
    tx: &mpsc::Sender<SignalEnvelope>,
    state: &SignalState,
    session_handle: &mut Option<Arc<PeerSession>>,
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
            if RoomId::try_new_url_safe(room_id.as_str()).is_err() {
                send_error(
                    tx,
                    "INVALID_ROOM_ID",
                    format!("Invalid room identifier '{room_id}'"),
                );
                return;
            }
            if metadata
                .as_deref()
                .is_some_and(|m| m.len() > MAX_METADATA_LEN)
            {
                send_error(tx, "PAYLOAD_TOO_LARGE", "Metadata exceeds 4 KiB limit");
                return;
            }
            if state.auth.is_required() {
                let Some(ref identity) = auth_identity else {
                    send_error(tx, "UNAUTHORIZED", "Valid authentication token is required");
                    return;
                };
                if let Some(ref allowed) = identity.allowed_room {
                    let allowed_match = room_id.as_str() == allowed
                        || state
                            .registry
                            .get(room_id)
                            .and_then(|r| r.parent_room_id.read().clone())
                            .is_some_and(|p| p.as_str() == allowed);
                    if !allowed_match {
                        send_error(
                            tx,
                            "FORBIDDEN_ROOM",
                            format!("Token is not permitted to join room '{room_id}'"),
                        );
                        return;
                    }
                }
            }

            if let Some(prev_session) = session_handle.take() {
                cleanup_peer_session(&prev_session, peer_id, state, "room_switch");
            }

            let resolved_name = auth_identity
                .as_ref()
                .and_then(|id| id.name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| name.trim().chars().take(64).collect());
            *peer_name = if resolved_name.is_empty() {
                "Anonymous".to_string()
            } else {
                resolved_name
            };

            let room = state.registry.get_or_create(room_id);
            let assigned_role = auth_identity
                .as_ref()
                .map(|id| id.role)
                .unwrap_or(PeerRole::Participant);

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
                peer_name.clone(),
                metadata.clone(),
                tx.clone(),
                assigned_role,
            ));

            if room.is_lobby_enabled() && !assigned_role.can_moderate() {
                let info = peer_session.info();
                peer_session.set_waiting_room(Some(Arc::clone(&room)));
                room.enqueue_waiting_peer(Arc::clone(&peer_session));
                *session_handle = Some(peer_session);
                let _ = tx.try_send(SignalEnvelope::new(SignalMessage::WaitingInLobby {
                    room_id: room_id.clone(),
                    message: "Waiting for host approval to join the room".to_string(),
                }));
                room.send_to_moderators(SignalMessage::LobbyPeerWaiting { peer: info });
                return;
            }

            let auto_host = !state.auth.is_required();
            match room.join_peer_with_auto_host(Arc::clone(&peer_session), auto_host) {
                Ok(final_role) => {
                    peer_session.set_active_room(Some(Arc::clone(&room)));
                    *session_handle = Some(peer_session);
                    info!(peer = %peer_id, name = %peer_name, room = %room_id, role = ?final_role, "Peer joined room successfully");
                    send_join_snapshot(peer_id, tx, &room, state);

                    if let Some(bridge) = state.media_bridge.as_ref() {
                        bridge.on_peer_joined_info(
                            room_id,
                            peer_id,
                            peer_name,
                            metadata.as_deref(),
                        );
                    }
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
            let Some((room_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot publish track when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_publish) {
                send_error(tx, "FORBIDDEN", "Viewers cannot publish media tracks");
                return;
            }
            let track_id = TrackId::new(format!("trk_{}", Uuid::new_v4().simple()));
            let track = TrackInfo {
                id: track_id.clone(),
                peer_id: peer_id.clone(),
                kind: *kind,
                source: source.chars().take(64).collect(),
                layers: layers.clone(),
            };

            room.publish_track(track.clone());
            if let Some(bridge) = state.media_bridge.as_ref() {
                bridge.on_track_published(&room_id, peer_id, &track);
            }

            let _ = tx.try_send(SignalEnvelope::new(SignalMessage::TrackPublished { track }));
            info!(peer = %peer_id, track = %track_id, kind = %kind, "Track published");
        }
        SignalMessage::UnpublishTrack { track_id } => {
            let Some((room_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(
                    tx,
                    "NOT_IN_ROOM",
                    "Cannot unpublish track when not in a room",
                );
                return;
            };
            let is_owner = room
                .tracks
                .get(track_id)
                .is_some_and(|t| t.peer_id == *peer_id);
            let is_mod = peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate);
            if !is_owner && !is_mod {
                send_error(tx, "FORBIDDEN", "Cannot unpublish another peer's track");
                return;
            }
            if room.unpublish_track(track_id).is_some() {
                if let Some(bridge) = state.media_bridge.as_ref() {
                    bridge.on_track_unpublished(&room_id, peer_id, track_id);
                }
            }
        }
        SignalMessage::Subscribe {
            track_id,
            preferred_layer,
        } => {
            if let Some((room_id, _)) = active_room_for(peer_id, session_handle) {
                if let Some(bridge) = state.media_bridge.as_ref() {
                    bridge.on_subscribe(&room_id, peer_id, track_id, *preferred_layer);
                }
            }
        }
        SignalMessage::Offer { sdp } => {
            let Some((room_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot send offer when not in a room");
                return;
            };
            if let Some(bridge) = state.media_bridge.as_ref() {
                match bridge.on_offer(&room_id, peer_id, sdp) {
                    Ok(Some(answer_sdp)) => {
                        let _ = tx.try_send(SignalEnvelope::new(SignalMessage::RemoteAnswer {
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
                        send_error(tx, e.code(), e.to_string());
                    }
                }
            } else {
                room.broadcast(
                    Some(peer_id),
                    SignalMessage::RemoteOffer { sdp: sdp.clone() },
                );
            }
        }
        SignalMessage::Answer { sdp } => {
            if let Some((_, room)) = active_room_for(peer_id, session_handle) {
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
            if let Some((room_id, room)) = active_room_for(peer_id, session_handle) {
                let consumed = if let Some(bridge) = state.media_bridge.as_ref() {
                    match bridge.on_ice_candidate(
                        &room_id,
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
            if let Some((room_id, _)) = active_room_for(peer_id, session_handle) {
                if let Some(bridge) = state.media_bridge.as_ref() {
                    bridge.on_layer_select(&room_id, peer_id, track_id, *layer);
                }
            }
        }
        SignalMessage::DataMessage {
            destination_peer_ids,
            payload,
            ..
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_publish) {
                send_error(tx, "FORBIDDEN", "Viewers cannot send room data messages");
                return;
            }
            if payload.len() > MAX_DATA_PAYLOAD_LEN || destination_peer_ids.len() > MAX_DEST_PEERS {
                send_error(tx, "PAYLOAD_TOO_LARGE", "Data message exceeds size limit");
                return;
            }
            room.send_direct_data(peer_id, destination_peer_ids, payload);
        }
        SignalMessage::Caption {
            text,
            language,
            is_final,
        } => {
            if let Some((_, room)) = active_room_for(peer_id, session_handle) {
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
            let Some((room_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot kick peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let kick_reason = reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("removed_by_moderator");
            if room.kick_peer(target_peer_id, kick_reason).is_some() {
                if let Some(bridge) = state.media_bridge.as_ref() {
                    bridge.on_peer_left_reason(&room_id, target_peer_id, kick_reason);
                }
            }
        }
        SignalMessage::MutePeer {
            target_peer_id,
            kind,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot mute peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let target = room.peers.get(target_peer_id).map(|e| e.value().clone());
            if let Some(target) = target {
                target.send(SignalMessage::MuteRequested {
                    by_peer_id: peer_id.clone(),
                    kind: *kind,
                });
            }
        }
        SignalMessage::SetRoomLock { locked } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot lock room when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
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
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot update lobby when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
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
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot approve peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(approved) = room.take_waiting_peer(target_peer_id) {
                let approved_id = approved.id.clone();
                let approved_name = approved.name.clone();
                let approved_meta = approved.metadata.clone();
                let approved_tx = approved.tx.clone();
                match room.join_peer(Arc::clone(&approved)) {
                    Ok(()) => {
                        approved.set_waiting_room(None);
                        approved.set_active_room(Some(Arc::clone(&room)));
                        send_join_snapshot(&approved_id, &approved_tx, &room, state);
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
                        approved.set_waiting_room(None);
                        send_error(&approved_tx, e.code(), e.to_string());
                    }
                }
            }
        }
        SignalMessage::RejectWaitingPeer {
            target_peer_id,
            reason,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot reject peer when not in a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(rejected) = room.remove_waiting_peer(target_peer_id) {
                rejected.set_waiting_room(None);
                rejected.send(SignalMessage::LobbyRejected {
                    room_id: room.id.clone(),
                    reason: reason
                        .clone()
                        .unwrap_or_else(|| "rejected_by_moderator".to_string()),
                });
            }
        }
        SignalMessage::SendLobbyMessage {
            target_peer_id,
            text,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot message lobby outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let sanitized: String = text.trim().chars().take(MAX_ANNOUNCEMENT_LEN).collect();
            if sanitized.is_empty() {
                return;
            }
            let msg = SignalMessage::LobbyMessageReceived {
                from_peer_name: peer_name.clone(),
                text: sanitized,
                timestamp_ms: current_timestamp_ms(),
            };
            if let Some(target_id) = target_peer_id {
                if let Some(waiter) = room.waiting_peers.get(target_id) {
                    waiter.value().send(msg);
                }
            } else {
                for entry in room.waiting_peers.iter() {
                    entry.value().send(msg.clone());
                }
            }
        }
        SignalMessage::UpdatePeerRole {
            target_peer_id,
            role,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot update role when not in a room");
                return;
            };
            if peer_role_in_room(peer_id, &room) != Some(PeerRole::Host) {
                send_error(tx, "FORBIDDEN", "Host role required to update peer roles");
                return;
            }
            let target = room.peers.get(target_peer_id).map(|e| e.value().clone());
            if let Some(target) = target {
                target.set_role(*role);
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
            let Some((room_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot create breakouts outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            for raw_name in names.iter().take(MAX_BREAKOUT_ROOMS) {
                let name: String = raw_name.trim().chars().take(64).collect();
                if name.is_empty() || room.breakout_rooms.len() >= MAX_BREAKOUT_ROOMS {
                    continue;
                }
                let breakout_id = room.next_breakout_room_id();
                state
                    .registry
                    .get_or_create_breakout(&room_id, &breakout_id, &name);
            }
            let rooms = state.registry.list_breakout_infos(&room);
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
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot assign breakout outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let Some(bo_name) = room.breakout_rooms.get(breakout_room_id).map(|v| v.clone()) else {
                send_error(tx, "BREAKOUT_NOT_FOUND", "Breakout room does not exist");
                return;
            };
            let target = room.peers.get(target_peer_id).map(|e| e.value().clone());
            if let Some(target) = target {
                target.send(SignalMessage::MoveToRoom {
                    target_room_id: breakout_room_id.clone(),
                    room_name: bo_name,
                    reason: "assigned_breakout".to_string(),
                });
            }
        }
        SignalMessage::BroadcastToBreakouts { message } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot broadcast outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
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
            let Some((parent_id, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot close breakouts outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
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
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_publish) {
                send_error(tx, "FORBIDDEN", "Viewers cannot send encrypted messages");
                return;
            }
            if ciphertext_b64.len() > MAX_ENCRYPTED_CIPHERTEXT_LEN
                || key_id.len() > 64
                || iv_b64.len() > 128
                || destination_peer_ids.len() > MAX_DEST_PEERS
                || sender_pub_key_b64
                    .as_deref()
                    .is_some_and(|k| k.len() > MAX_PUB_KEY_LEN)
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
        SignalMessage::E2eeKeyAnnounce {
            key_id,
            public_key_b64,
        } => {
            if let Some((_, room)) = active_room_for(peer_id, session_handle) {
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
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_publish) {
                send_error(tx, "FORBIDDEN", "Viewers cannot edit the whiteboard");
                return;
            }
            let encoded_len = serde_json::to_string(payload).map_or(usize::MAX, |s| s.len());
            if encoded_len > MAX_WHITEBOARD_PAYLOAD_LEN {
                send_error(
                    tx,
                    "PAYLOAD_TOO_LARGE",
                    "Whiteboard op exceeds 32 KiB limit",
                );
                return;
            }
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
        SignalMessage::WhiteboardSyncRequest => {
            if let Some((_, room)) = active_room_for(peer_id, session_handle) {
                let ops = room.whiteboard_snapshot();
                let _ = tx.try_send(SignalEnvelope::new(SignalMessage::WhiteboardSnapshot {
                    ops,
                }));
            }
        }
        SignalMessage::CreatePoll { question, options } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot create poll outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_publish) {
                send_error(tx, "FORBIDDEN", "Viewers cannot create polls");
                return;
            }
            match room.create_poll(peer_id, peer_name, question, options) {
                Ok(poll) => room.broadcast(None, SignalMessage::PollCreated { poll }),
                Err(e) => send_error(tx, e.code(), e.to_string()),
            }
        }
        SignalMessage::VotePoll {
            poll_id,
            option_index,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot vote outside a room");
                return;
            };
            match room.vote_poll(poll_id, peer_id, *option_index) {
                Ok(poll) => room.broadcast(None, SignalMessage::PollUpdated { poll }),
                Err(e) => send_error(tx, e.code(), e.to_string()),
            }
        }
        SignalMessage::ClosePoll { poll_id } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot close poll outside a room");
                return;
            };
            let is_mod = peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate);
            match room.close_poll(poll_id, peer_id, is_mod) {
                Ok(true) => room.broadcast(
                    None,
                    SignalMessage::PollClosed {
                        poll_id: poll_id.clone(),
                    },
                ),
                Ok(false) => {}
                Err(e) => send_error(tx, e.code(), e.to_string()),
            }
        }
        SignalMessage::PollsSyncRequest => {
            if let Some((_, room)) = active_room_for(peer_id, session_handle) {
                let _ = tx.try_send(SignalEnvelope::new(SignalMessage::PollsSnapshot {
                    polls: room.polls_snapshot(),
                }));
            }
        }
        SignalMessage::SetSpotlight {
            peer_id: target_peer_id,
        } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot set spotlight outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            if let Some(ref target) = target_peer_id {
                if !room.peers.contains_key(target) {
                    send_error(tx, "PEER_NOT_FOUND", "Target peer is not in this room");
                    return;
                }
            }
            room.set_spotlight(target_peer_id.clone());
            room.broadcast(
                None,
                SignalMessage::SpotlightUpdated {
                    peer_id: target_peer_id.clone(),
                    by_peer_id: peer_id.clone(),
                },
            );
        }
        SignalMessage::PinMessage { text } => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot pin message outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            let sanitized: String = text.trim().chars().take(MAX_ANNOUNCEMENT_LEN).collect();
            if sanitized.is_empty() {
                return;
            }
            let pinned = PinnedMessageInfo {
                text: sanitized,
                pinned_by_peer_id: peer_id.clone(),
                pinned_by_name: peer_name.clone(),
                timestamp_ms: current_timestamp_ms(),
            };
            room.set_pinned_message(Some(pinned.clone()));
            room.broadcast(
                None,
                SignalMessage::PinnedMessageUpdated {
                    message: Some(pinned),
                },
            );
        }
        SignalMessage::UnpinMessage => {
            let Some((_, room)) = active_room_for(peer_id, session_handle) else {
                send_error(tx, "NOT_IN_ROOM", "Cannot unpin message outside a room");
                return;
            };
            if !peer_role_in_room(peer_id, &room).is_some_and(PeerRole::can_moderate) {
                send_error(tx, "FORBIDDEN", "Host or moderator role required");
                return;
            }
            room.set_pinned_message(None);
            room.broadcast(None, SignalMessage::PinnedMessageUpdated { message: None });
        }
        SignalMessage::Leave => {
            if let Some(session) = session_handle.take() {
                cleanup_peer_session(&session, peer_id, state, "voluntary_leave");
            }
        }
        SignalMessage::Ping => {
            let _ = tx.try_send(SignalEnvelope::new(SignalMessage::Pong));
        }
        _ => {
            debug!(peer = %peer_id, "Ignored server-to-client message sent by client");
        }
    }
}

fn send_join_snapshot(
    peer_id: &PeerId,
    tx: &mpsc::Sender<SignalEnvelope>,
    room: &RoomSession,
    state: &SignalState,
) {
    let (peers, active_tracks) = room.get_snapshot();
    let _ = tx.try_send(SignalEnvelope::new(SignalMessage::RoomJoined {
        room_id: room.id.clone(),
        self_peer_id: peer_id.clone(),
        peers,
        active_tracks,
    }));
    let _ = tx.try_send(SignalEnvelope::new(SignalMessage::RoomStateUpdated {
        locked: room.is_locked(),
        lobby_enabled: room.is_lobby_enabled(),
    }));
    if !room.breakout_rooms.is_empty() {
        let _ = tx.try_send(SignalEnvelope::new(SignalMessage::BreakoutRoomsUpdated {
            parent_room_id: room.id.clone(),
            rooms: state.registry.list_breakout_infos(room),
        }));
    }
    if let Some(pinned) = room.pinned_message() {
        let _ = tx.try_send(SignalEnvelope::new(SignalMessage::PinnedMessageUpdated {
            message: Some(pinned),
        }));
    }
    if let Some(spot) = room.spotlight() {
        let _ = tx.try_send(SignalEnvelope::new(SignalMessage::SpotlightUpdated {
            peer_id: Some(spot),
            by_peer_id: peer_id.clone(),
        }));
    }
    let polls = room.polls_snapshot();
    if !polls.is_empty() {
        let _ = tx.try_send(SignalEnvelope::new(SignalMessage::PollsSnapshot { polls }));
    }
}
