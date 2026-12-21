use crate::bridge::MediaBridge;
use crate::registry::{PeerSession, RoomRegistry, RoomSession};
use alvio_core::{PeerId, RoomId, TrackId};
use alvio_protocol::{SignalEnvelope, SignalMessage, TrackInfo};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

#[derive(Clone)]
pub struct SignalState {
    pub registry: RoomRegistry,
    pub node_id: String,
    pub media_bridge: Option<Arc<dyn MediaBridge>>,
}

/// Upgrades HTTP request to WebSocket signaling connection.
pub async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    State(state): State<SignalState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: SignalState) {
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
    let mut peer_name = "Anonymous".to_string();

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

async fn handle_client_message(
    peer_id: &PeerId,
    peer_name: &mut String,
    message: &SignalMessage,
    tx: &mpsc::UnboundedSender<SignalEnvelope>,
    state: &SignalState,
    current_room: &mut Option<Arc<RoomSession>>,
    current_room_id: &mut Option<RoomId>,
) {
    match message {
        SignalMessage::Connect { .. } => {
            debug!(peer = %peer_id, "Received Connect handshake message");
        }
        SignalMessage::Join {
            room_id,
            peer_name: name,
            metadata,
        } => {
            *peer_name = name.clone();
            let room = state.registry.get_or_create(room_id);

            let peer_session = Arc::new(PeerSession::new(
                peer_id.clone(),
                name.clone(),
                metadata.clone(),
                tx.clone(),
            ));

            match room.join_peer(peer_session) {
                Ok(()) => {
                    info!(peer = %peer_id, name = %name, room = %room_id, "Peer joined room successfully");
                    let (peers, active_tracks) = room.get_snapshot();

                    let _ = tx.send(SignalEnvelope::new(SignalMessage::RoomJoined {
                        room_id: room_id.clone(),
                        self_peer_id: peer_id.clone(),
                        peers,
                        active_tracks,
                    }));

                    if let Some(bridge) = state.media_bridge.as_ref() {
                        bridge.on_peer_joined_info(room_id, peer_id, name, metadata.as_deref());
                    }

                    *current_room = Some(room);
                    *current_room_id = Some(room_id.clone());
                }
                Err(e) => {
                    warn!(peer = %peer_id, room = %room_id, error = %e, "Failed to join room");
                    let _ = tx.send(SignalEnvelope::new(SignalMessage::Error {
                        code: e.code().to_string(),
                        message: e.to_string(),
                    }));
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
                    let timestamp_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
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
        SignalMessage::Leave => {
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
