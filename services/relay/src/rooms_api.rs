//! Auth-protected REST room management and JWT minting API (`/api/rooms/*`, `/api/tokens`).

use crate::media::SfuMediaEngine;
use alvio_core::{PeerId, RoomId, StreamKind};
use alvio_egress::RecordingManager;
use alvio_protocol::{PeerInfo, PeerRole, SignalMessage};
use alvio_signal::{AlvioJwtClaims, AuthVerifier, MediaBridge, RoomRegistry};
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Shared state backing `/api/rooms/*` and `/api/tokens`.
#[derive(Clone)]
pub struct RoomsApiState {
    registry: RoomRegistry,
    media_engine: SfuMediaEngine,
    recording_manager: Arc<RecordingManager>,
    auth: Arc<AuthVerifier>,
    jwt_secret: Option<String>,
    node_id: String,
}

impl RoomsApiState {
    pub fn new(
        registry: RoomRegistry,
        media_engine: SfuMediaEngine,
        recording_manager: Arc<RecordingManager>,
        auth: Arc<AuthVerifier>,
        jwt_secret: Option<String>,
        node_id: String,
    ) -> Self {
        Self {
            registry,
            media_engine,
            recording_manager,
            auth,
            jwt_secret,
            node_id,
        }
    }
}

pub(crate) fn extract_token(
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth.strip_prefix("Bearer ").map(str::trim) {
            if !tok.is_empty() {
                return Some(tok.to_string());
            }
        }
    }
    query
        .get("token")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub(crate) fn require_admin_auth(
    verifier: &AuthVerifier,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !verifier.is_required() {
        return Ok(());
    }
    let token = extract_token(headers, query);
    let identity = verifier.verify_token(token.as_deref()).map_err(|e| {
        (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
    })?;
    if matches!(verifier, AuthVerifier::JwtHs256(_)) && !identity.role.can_moderate() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Host or moderator role required" })),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct RoomSummary {
    pub room_id: String,
    pub peer_count: usize,
    pub waiting_count: usize,
    pub locked: bool,
    pub lobby_enabled: bool,
    pub breakout_count: usize,
    pub recording: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KickRequest {
    pub peer_id: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MuteRequest {
    pub peer_id: String,
    #[serde(default = "default_audio_kind")]
    pub kind: StreamKind,
}

fn default_audio_kind() -> StreamKind {
    StreamKind::Audio
}

#[derive(Debug, Clone, Deserialize)]
pub struct LockRequest {
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub lobby_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MintTokenRequest {
    pub room: String,
    pub sub: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<PeerRole>,
    #[serde(default = "default_ttl")]
    pub ttl_secs: u64,
}

fn default_ttl() -> u64 {
    3600
}

pub fn create_rooms_router(state: RoomsApiState) -> Router {
    Router::new()
        .route("/rooms", get(list_rooms_handler))
        .route("/rooms/{room_id}/peers", get(list_peers_handler))
        .route("/rooms/{room_id}/kick", post(kick_peer_handler))
        .route("/rooms/{room_id}/mute", post(mute_peer_handler))
        .route("/rooms/{room_id}/lock", post(lock_room_handler))
        .route("/tokens", post(mint_token_handler))
        .with_state(state)
}

async fn list_rooms_handler(
    State(state): State<RoomsApiState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let mut rooms: Vec<RoomSummary> = state
        .registry
        .list_rooms()
        .into_iter()
        .map(|r| RoomSummary {
            room_id: r.id.to_string(),
            peer_count: r.peers.len(),
            waiting_count: r.waiting_peers.len(),
            locked: r.is_locked(),
            lobby_enabled: r.is_lobby_enabled(),
            breakout_count: r.breakout_rooms.len(),
            recording: state.recording_manager.is_room_recording(&r.id),
        })
        .collect();
    rooms.sort_unstable_by(|a, b| a.room_id.cmp(&b.room_id));
    (StatusCode::OK, Json(serde_json::json!({ "rooms": rooms })))
}

async fn list_peers_handler(
    State(state): State<RoomsApiState>,
    Path(room_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let rid = RoomId::from(room_id);
    let Some(room) = state.registry.get(&rid) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Room '{rid}' not found") })),
        );
    };
    let peers: Vec<PeerInfo> = room.peers.iter().map(|e| e.value().info()).collect();
    (StatusCode::OK, Json(serde_json::json!({ "peers": peers })))
}

async fn kick_peer_handler(
    State(state): State<RoomsApiState>,
    Path(room_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<KickRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let rid = RoomId::from(room_id);
    let Some(room) = state.registry.get(&rid) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Room '{rid}' not found") })),
        );
    };
    let pid = PeerId::from(req.peer_id);
    let reason = req
        .reason
        .unwrap_or_else(|| "removed_via_admin_api".to_string());
    if room.kick_peer(&pid, &reason).is_some() {
        state.media_engine.on_peer_left_reason(&rid, &pid, &reason);
        (
            StatusCode::OK,
            Json(serde_json::json!({ "kicked": true, "peer_id": pid.as_str() })),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Peer '{pid}' not found") })),
        )
    }
}

async fn mute_peer_handler(
    State(state): State<RoomsApiState>,
    Path(room_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<MuteRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let rid = RoomId::from(room_id);
    let Some(room) = state.registry.get(&rid) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Room '{rid}' not found") })),
        );
    };
    let pid = PeerId::from(req.peer_id);
    let target = room.peers.get(&pid).map(|e| e.value().clone());
    if let Some(target) = target {
        target.send(SignalMessage::MuteRequested {
            by_peer_id: PeerId::from("admin-api"),
            kind: req.kind,
        });
        (
            StatusCode::OK,
            Json(serde_json::json!({ "muted": true, "peer_id": pid.as_str() })),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Peer '{pid}' not found") })),
        )
    }
}

async fn lock_room_handler(
    State(state): State<RoomsApiState>,
    Path(room_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<LockRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let rid = RoomId::from(room_id);
    let Some(room) = state.registry.get(&rid) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Room '{rid}' not found") })),
        );
    };
    if let Some(locked) = req.locked {
        room.set_locked(locked);
    }
    if let Some(lobby) = req.lobby_enabled {
        room.set_lobby_enabled(lobby);
    }
    room.broadcast(
        None,
        SignalMessage::RoomStateUpdated {
            locked: room.is_locked(),
            lobby_enabled: room.is_lobby_enabled(),
        },
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "room_id": rid.as_str(),
            "locked": room.is_locked(),
            "lobby_enabled": room.is_lobby_enabled()
        })),
    )
}

async fn mint_token_handler(
    State(state): State<RoomsApiState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<MintTokenRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    let Some(ref secret) = state.jwt_secret.as_deref().filter(|s| !s.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "auth.secret_key (or ALVIO_AUTH_SECRET_KEY) must be configured to mint JWT tokens"
            })),
        );
    };
    if RoomId::try_new_url_safe(req.room.trim()).is_err() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid room identifier" })),
        );
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let claims = AlvioJwtClaims {
        sub: req.sub,
        name: req.name,
        room: Some(req.room),
        role: req.role.unwrap_or(PeerRole::Participant),
        exp: now.saturating_add(req.ttl_secs.clamp(60, 86_400 * 7)),
        nbf: Some(now.saturating_sub(5)),
        iss: Some(state.node_id),
    };
    match AuthVerifier::sign_hs256(secret, &claims) {
        Ok(token) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "token": token, "expires_at": claims.exp })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        ),
    }
}
