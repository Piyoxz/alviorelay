use crate::error::IngressError;
use crate::session::WhipRegistry;
use alvio_core::{PeerId, RoomId};
use alvio_signal::{MediaBridge, PeerSession, RoomRegistry, PEER_CHANNEL_CAPACITY};
use alvio_webrtc::AlvioTransport;
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::{debug, info, warn};
use uuid::Uuid;

const MAX_WHIP_CANDIDATES: usize = 64;

/// Shared application state for the WHIP ingress service.
#[derive(Clone)]
pub struct WhipState {
    pub whip_registry: WhipRegistry,
    pub room_registry: RoomRegistry,
    pub rtc_bind_addr: SocketAddr,
    pub expected_bearer_token: Option<String>,
    pub media_bridge: Option<Arc<dyn MediaBridge>>,
}

impl WhipState {
    pub fn new(
        whip_registry: WhipRegistry,
        room_registry: RoomRegistry,
        rtc_bind_addr: SocketAddr,
        expected_bearer_token: Option<String>,
    ) -> Self {
        Self {
            whip_registry,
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

pub(crate) fn add_cors_headers(headers: &mut HeaderMap) {
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("POST, DELETE, PATCH, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization, If-Match"),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Location, Link, ETag"),
    );
}

pub(crate) fn verify_bearer(
    expected_token: &Option<String>,
    headers: &HeaderMap,
) -> Result<Option<String>, IngressError> {
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim);

    if let Some(ref expected) = expected_token {
        let Some(token) = provided else {
            return Err(IngressError::Unauthorized);
        };
        if !alvio_signal::auth::constant_time_eq_hashed(expected.as_bytes(), token.as_bytes()) {
            return Err(IngressError::Unauthorized);
        }
        Ok(Some(token.to_string()))
    } else {
        Ok(provided.map(ToString::to_string))
    }
}

/// Standard WHIP OPTIONS preflight handler for CORS and protocol discovery.
pub async fn whip_options_handler() -> impl IntoResponse {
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

/// Standard WHIP POST handler accepting an SDP Offer and returning an SDP Answer with 201 Created.
pub async fn whip_publish_handler(
    State(state): State<WhipState>,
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

    let stream_key = verify_bearer(&state.expected_bearer_token, &headers).inspect_err(|_| {
        warn!(room = %room_id_str, "WHIP ingress rejected: unauthorized token");
    })?;

    let sdp_trimmed = sdp_offer.trim();
    if sdp_trimmed.is_empty() {
        return Err(IngressError::InvalidSdp(
            "SDP offer cannot be empty".to_string(),
        ));
    }

    let room_id = RoomId::try_new_url_safe(room_id_str.trim())
        .map_err(|e| IngressError::InvalidSdp(format!("Invalid room_id: {e}")))?;
    let peer_id = PeerId::from(format!("whip_{}", Uuid::new_v4().simple()));

    let (tx, _rx) = tokio::sync::mpsc::channel(PEER_CHANNEL_CAPACITY);
    let room = state.room_registry.get_or_create(&room_id);
    if room.is_locked() {
        return Err(IngressError::Unauthorized);
    }

    let peer = Arc::new(PeerSession::new(
        peer_id.clone(),
        "WHIP Broadcaster".to_string(),
        None,
        tx,
    ));
    room.join_peer(peer)
        .map_err(|e| IngressError::RoomCapacityExceeded(e.to_string()))?;

    let sdp_answer = if let Some(ref bridge) = state.media_bridge {
        bridge.on_peer_joined_info(&room_id, &peer_id, "WHIP Broadcaster", None);
        match bridge.on_offer(&room_id, &peer_id, sdp_trimmed) {
            Ok(Some(ans)) => ans,
            Ok(None) => {
                rollback_peer(&state, &room_id, &peer_id, "no_sdp_answer");
                return Err(IngressError::Transport(
                    "MediaBridge returned no SDP answer for WHIP offer".to_string(),
                ));
            }
            Err(e) => {
                rollback_peer(&state, &room_id, &peer_id, "sdp_negotiation_failure");
                return Err(IngressError::InvalidSdp(e.to_string()));
            }
        }
    } else {
        let mut transport = match AlvioTransport::new(state.rtc_bind_addr) {
            Ok(t) => t,
            Err(e) => {
                rollback_peer(&state, &room_id, &peer_id, "transport_init_failure");
                return Err(IngressError::Transport(e.to_string()));
            }
        };
        match transport.accept_remote_offer(sdp_trimmed) {
            Ok(ans) => ans,
            Err(e) => {
                rollback_peer(&state, &room_id, &peer_id, "sdp_negotiation_failure");
                return Err(IngressError::InvalidSdp(e.to_string()));
            }
        }
    };

    let session = state
        .whip_registry
        .create_session(room_id.clone(), peer_id.clone(), stream_key);

    info!(
        resource_id = %session.resource_id,
        %room_id,
        %peer_id,
        wired = state.media_bridge.is_some(),
        "WHIP session successfully established via 201 Created"
    );

    let mut resp_headers = HeaderMap::new();
    add_cors_headers(&mut resp_headers);
    resp_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/sdp"),
    );

    let resource_url = format!("/whip/resource/{}", session.resource_id);
    if let Ok(loc_val) = HeaderValue::from_str(&resource_url) {
        resp_headers.insert(header::LOCATION, loc_val);
    }

    let link_hdr = format!(
        "<{}>; rel=\"urn:ietf:params:whip:resource-url\"",
        resource_url
    );
    if let Ok(link_val) = HeaderValue::from_str(&link_hdr) {
        resp_headers.insert(header::LINK, link_val);
    }

    if let Ok(etag_val) = HeaderValue::from_str(&session.etag) {
        resp_headers.insert(header::ETAG, etag_val);
    }

    Ok((StatusCode::CREATED, resp_headers, sdp_answer).into_response())
}

fn rollback_peer(state: &WhipState, room_id: &RoomId, peer_id: &PeerId, reason: &str) {
    if let Some(ref bridge) = state.media_bridge {
        bridge.on_peer_left_reason(room_id, peer_id, reason);
    }
    if let Some(r) = state.room_registry.get(room_id) {
        r.leave_peer(peer_id, reason);
    }
    state.room_registry.purge_empty_rooms();
}

/// Standard WHIP DELETE handler to terminate an active publisher session.
pub async fn whip_delete_handler(
    State(state): State<WhipState>,
    Path(resource_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, IngressError> {
    let _ = verify_bearer(&state.expected_bearer_token, &headers)?;

    let session = state
        .whip_registry
        .remove(&resource_id)
        .ok_or_else(|| IngressError::SessionNotFound(resource_id.clone()))?;

    rollback_peer(
        &state,
        &session.room_id,
        &session.peer_id,
        "WHIP publishing session terminated via DELETE",
    );

    info!(
        %resource_id,
        room_id = %session.room_id,
        peer_id = %session.peer_id,
        "WHIP publishing session terminated via DELETE"
    );

    let mut resp_headers = HeaderMap::new();
    add_cors_headers(&mut resp_headers);
    Ok((StatusCode::NO_CONTENT, resp_headers).into_response())
}

/// Standard WHIP PATCH handler to receive remote trickle ICE candidate fragments.
pub async fn whip_patch_handler(
    State(state): State<WhipState>,
    Path(resource_id): Path<String>,
    headers: HeaderMap,
    candidate_body: String,
) -> Result<Response, IngressError> {
    let _ = verify_bearer(&state.expected_bearer_token, &headers)?;

    if let Some(ct) = headers.get(header::CONTENT_TYPE) {
        let ct_str = ct.to_str().unwrap_or_default();
        if !ct_str.starts_with("application/trickle-ice-sdpfrag")
            && !ct_str.starts_with("text/plain")
        {
            return Err(IngressError::UnsupportedContentType(ct_str.to_string()));
        }
    }

    let session = state
        .whip_registry
        .get(&resource_id)
        .ok_or_else(|| IngressError::SessionNotFound(resource_id.clone()))?;

    let fragment_trimmed = candidate_body.trim();
    if !fragment_trimmed.is_empty() {
        debug!(%resource_id, len = fragment_trimmed.len(), "Received trickle ICE candidate fragment via PATCH");
        {
            let mut cands = session.candidates.lock();
            if cands.len() < MAX_WHIP_CANDIDATES {
                cands.push(fragment_trimmed.to_string());
            }
        }
        if let Some(ref bridge) = state.media_bridge {
            for line in fragment_trimmed.lines() {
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
