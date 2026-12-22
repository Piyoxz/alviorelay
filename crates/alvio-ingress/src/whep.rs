//! IETF WHEP (WebRTC-HTTP Egress Protocol) sub-second WebRTC playback endpoints.

use crate::error::IngressError;
use crate::handler::{add_cors_headers, verify_bearer};
use crate::session::WhipRegistry;
use alvio_core::{PeerId, RoomId};
use alvio_signal::{MediaBridge, PeerSession, RoomRegistry, PEER_CHANNEL_CAPACITY};
use alvio_webrtc::AlvioTransport;
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{options, post},
    Router,
};
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::info;
use uuid::Uuid;

const MAX_WHEP_CANDIDATES: usize = 64;

/// Shared application state backing `/whep/*` egress playback endpoints.
#[derive(Clone)]
pub struct WhepState {
    pub whep_registry: WhipRegistry,
    pub room_registry: RoomRegistry,
    pub rtc_bind_addr: SocketAddr,
    pub expected_bearer_token: Option<String>,
    pub media_bridge: Option<Arc<dyn MediaBridge>>,
}

impl WhepState {
    pub fn new(
        whep_registry: WhipRegistry,
        room_registry: RoomRegistry,
        rtc_bind_addr: SocketAddr,
        expected_bearer_token: Option<String>,
    ) -> Self {
        Self {
            whep_registry,
            room_registry,
            rtc_bind_addr,
            expected_bearer_token,
            media_bridge: None,
        }
    }

    pub fn with_media_bridge(mut self, bridge: Arc<dyn MediaBridge>) -> Self {
        self.media_bridge = Some(bridge);
        self
    }
}

/// Builds the Axum router mounting all WHEP endpoints.
pub fn create_whep_router(state: WhepState) -> Router {
    Router::new()
        .route(
            "/{room_id}",
            post(whep_play_handler).options(whep_options_handler),
        )
        .route(
            "/resource/{resource_id}",
            options(whep_options_handler)
                .delete(whep_delete_handler)
                .patch(whep_patch_handler),
        )
        .with_state(state)
}

pub async fn whep_options_handler() -> impl IntoResponse {
    let mut headers = HeaderMap::new();
    add_cors_headers(&mut headers);
    headers.insert(
        header::ALLOW,
        HeaderValue::from_static("POST, DELETE, PATCH, OPTIONS"),
    );
    headers.insert(
        header::HeaderName::from_static("accept-post"),
        HeaderValue::from_static("application/sdp"),
    );
    headers.insert(
        header::HeaderName::from_static("accept-patch"),
        HeaderValue::from_static("application/trickle-ice-sdpfrag"),
    );
    (StatusCode::NO_CONTENT, headers)
}

pub async fn whep_play_handler(
    State(state): State<WhepState>,
    Path(room_id_str): Path<String>,
    headers: HeaderMap,
    sdp_offer: String,
) -> Result<Response, IngressError> {
    if let Some(content_type) = headers.get(header::CONTENT_TYPE) {
        let ct = content_type.to_str().unwrap_or_default();
        if !ct.starts_with("application/sdp") && !ct.starts_with("text/plain") {
            return Err(IngressError::UnsupportedContentType(ct.to_string()));
        }
    } else {
        return Err(IngressError::UnsupportedContentType(
            "missing Content-Type".to_string(),
        ));
    }

    let token = verify_bearer(&state.expected_bearer_token, &headers)?;
    let sdp_trimmed = sdp_offer.trim();
    if sdp_trimmed.is_empty() {
        return Err(IngressError::InvalidSdp(
            "SDP offer cannot be empty".to_string(),
        ));
    }

    let room_id = RoomId::try_new_url_safe(room_id_str.trim())
        .map_err(|e| IngressError::InvalidSdp(format!("Invalid room_id: {e}")))?;
    let peer_id = PeerId::from(format!("whep_{}", Uuid::new_v4().simple()));
    let (tx, _rx) = tokio::sync::mpsc::channel(PEER_CHANNEL_CAPACITY);
    let room = state.room_registry.get_or_create(&room_id);
    if room.is_locked() {
        return Err(IngressError::Unauthorized);
    }

    let peer = Arc::new(PeerSession::with_role(
        peer_id.clone(),
        "WHEP Viewer".to_string(),
        None,
        tx,
        alvio_signal::PeerRole::Viewer,
    ));
    room.join_peer(peer)
        .map_err(|e| IngressError::RoomCapacityExceeded(e.to_string()))?;

    let sdp_answer = if let Some(ref bridge) = state.media_bridge {
        bridge.on_peer_joined_info(&room_id, &peer_id, "WHEP Viewer", None);
        match bridge.on_offer(&room_id, &peer_id, sdp_trimmed) {
            Ok(Some(ans)) => ans,
            Ok(None) => {
                rollback_whep(&state, &room_id, &peer_id, "no_sdp_answer");
                return Err(IngressError::Transport(
                    "MediaBridge returned no SDP answer for WHEP offer".to_string(),
                ));
            }
            Err(e) => {
                rollback_whep(&state, &room_id, &peer_id, "sdp_negotiation_failure");
                return Err(IngressError::InvalidSdp(e.to_string()));
            }
        }
    } else {
        let mut transport = match AlvioTransport::new(state.rtc_bind_addr) {
            Ok(t) => t,
            Err(e) => {
                rollback_whep(&state, &room_id, &peer_id, "transport_init_failure");
                return Err(IngressError::Transport(e.to_string()));
            }
        };
        match transport.accept_remote_offer(sdp_trimmed) {
            Ok(ans) => ans,
            Err(e) => {
                rollback_whep(&state, &room_id, &peer_id, "sdp_negotiation_failure");
                return Err(IngressError::InvalidSdp(e.to_string()));
            }
        }
    };

    let session = state
        .whep_registry
        .create_session(room_id.clone(), peer_id.clone(), token);

    info!(resource_id = %session.resource_id, %room_id, %peer_id, "WHEP viewer session established");

    let mut resp_headers = HeaderMap::new();
    add_cors_headers(&mut resp_headers);
    resp_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/sdp"),
    );
    let resource_url = format!("/whep/resource/{}", session.resource_id);
    if let Ok(loc_val) = HeaderValue::from_str(&resource_url) {
        resp_headers.insert(header::LOCATION, loc_val);
    }
    if let Ok(etag_val) = HeaderValue::from_str(&session.etag) {
        resp_headers.insert(header::ETAG, etag_val);
    }

    Ok((StatusCode::CREATED, resp_headers, sdp_answer).into_response())
}

fn rollback_whep(state: &WhepState, room_id: &RoomId, peer_id: &PeerId, reason: &str) {
    if let Some(ref bridge) = state.media_bridge {
        bridge.on_peer_left_reason(room_id, peer_id, reason);
    }
    if let Some(r) = state.room_registry.get(room_id) {
        r.leave_peer(peer_id, reason);
    }
    state.room_registry.purge_empty_rooms();
}

pub async fn whep_patch_handler(
    State(state): State<WhepState>,
    Path(resource_id): Path<String>,
    headers: HeaderMap,
    candidate_body: String,
) -> Result<Response, IngressError> {
    let _ = verify_bearer(&state.expected_bearer_token, &headers)?;
    let session = state
        .whep_registry
        .get(&resource_id)
        .ok_or_else(|| IngressError::SessionNotFound(resource_id.clone()))?;

    let fragment = candidate_body.trim();
    if !fragment.is_empty() {
        {
            let mut cands = session.candidates.lock();
            if cands.len() < MAX_WHEP_CANDIDATES {
                cands.push(fragment.to_string());
            }
        }
        if let Some(ref bridge) = state.media_bridge {
            for line in fragment.lines() {
                let l = line.trim();
                if l.starts_with("a=candidate:") || l.starts_with("candidate:") {
                    let _ =
                        bridge.on_ice_candidate(&session.room_id, &session.peer_id, l, None, None);
                }
            }
        }
    }

    let mut resp_headers = HeaderMap::new();
    add_cors_headers(&mut resp_headers);
    Ok((StatusCode::NO_CONTENT, resp_headers).into_response())
}

pub async fn whep_delete_handler(
    State(state): State<WhepState>,
    Path(resource_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, IngressError> {
    let _ = verify_bearer(&state.expected_bearer_token, &headers)?;
    let session = state
        .whep_registry
        .remove(&resource_id)
        .ok_or_else(|| IngressError::SessionNotFound(resource_id.clone()))?;

    rollback_whep(
        &state,
        &session.room_id,
        &session.peer_id,
        "WHEP viewer session terminated via DELETE",
    );

    let mut resp_headers = HeaderMap::new();
    add_cors_headers(&mut resp_headers);
    Ok((StatusCode::NO_CONTENT, resp_headers).into_response())
}
