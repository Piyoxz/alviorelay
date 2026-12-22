//! Auth-protected REST API wiring `alvio-egress` (`RecordingManager` + `LiveEgressWorker`) into `alvio-relay`.

use crate::media::SfuMediaEngine;
use crate::rooms_api::require_admin_auth;
use alvio_core::RoomId;
use alvio_egress::{
    EgressEngine, EgressLayout, EgressWorkerOptions, LiveEgressWorker, OutputFormat,
    RecordingConfig, RecordingManager,
};
use alvio_hooks::{WebhookDispatcher, WebhookEvent};
use alvio_observe::get_metrics;
use alvio_signal::AuthVerifier;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, Path as StdPath};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

/// Shared state backing `/api/egress/*`.
#[derive(Clone)]
pub struct EgressApiState {
    enabled: bool,
    manager: Arc<RecordingManager>,
    media_engine: SfuMediaEngine,
    webhooks: WebhookDispatcher,
    auth: Arc<AuthVerifier>,
    workers: Arc<DashMap<String, LiveEgressWorker>>,
    session_rooms: Arc<DashMap<String, RoomId>>,
}

impl EgressApiState {
    pub fn new(
        enabled: bool,
        manager: Arc<RecordingManager>,
        media_engine: SfuMediaEngine,
        webhooks: WebhookDispatcher,
    ) -> Self {
        Self::with_auth(
            enabled,
            manager,
            media_engine,
            webhooks,
            Arc::new(AuthVerifier::no_auth()),
        )
    }

    pub fn with_auth(
        enabled: bool,
        manager: Arc<RecordingManager>,
        media_engine: SfuMediaEngine,
        webhooks: WebhookDispatcher,
        auth: Arc<AuthVerifier>,
    ) -> Self {
        Self {
            enabled,
            manager,
            media_engine,
            webhooks,
            auth,
            workers: Arc::new(DashMap::new()),
            session_rooms: Arc::new(DashMap::new()),
        }
    }

    /// Gracefully stops and flushes all active recording workers during server shutdown.
    pub async fn flush_all(&self) {
        let ids: Vec<String> = self.workers.iter().map(|e| e.key().clone()).collect();
        for id in ids {
            if let Some((_, room_id)) = self.session_rooms.remove(&id) {
                self.media_engine.detach_egress_tap(&room_id);
            }
            let _ = self.manager.stop_recording(&id);
            if let Some((_, worker)) = self.workers.remove(&id) {
                if let Err(e) = worker.finish().await {
                    warn!(session = %id, error = %e, "Failed flushing egress worker during shutdown");
                }
            }
        }
        get_metrics().recordings_active.store(0, Ordering::Relaxed);
    }

    fn emit_webhook(&self, event: WebhookEvent) {
        if self.webhooks.is_enabled() {
            get_metrics()
                .webhooks_dispatched
                .fetch_add(1, Ordering::Relaxed);
            let _ = self.webhooks.dispatch(event);
        }
    }
}

fn validate_dest_path(path: &str) -> Result<String, &'static str> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return Err("Invalid destination_path");
    }
    if path.chars().any(|c| c.is_control()) {
        return Err("Invalid characters in destination_path");
    }
    let mut has_normal = false;
    for comp in StdPath::new(path).components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => continue,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("destination_path must be a safe relative path without '..'");
            }
        }
    }
    if !has_normal {
        return Err("Invalid destination_path");
    }
    Ok(path.to_string())
}

fn validate_rtmp_url(url: &str) -> bool {
    let trimmed = url.trim();
    (trimmed.starts_with("rtmp://") || trimmed.starts_with("rtmps://"))
        && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Request body for `POST /api/egress/start`.
#[derive(Debug, Clone, Deserialize)]
pub struct StartEgressRequest {
    pub room_id: String,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub grid_slots: Option<usize>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub destination_path: Option<String>,
    #[serde(default)]
    pub rtmp_url: Option<String>,
    #[serde(default = "default_true")]
    pub record_audio: bool,
    #[serde(default = "default_true")]
    pub record_video: bool,
}

fn default_true() -> bool {
    true
}

/// Request body for `POST /api/egress/stop`.
#[derive(Debug, Clone, Deserialize)]
pub struct StopEgressRequest {
    pub session_id: String,
}

/// Response body for `POST /api/egress/start`.
#[derive(Debug, Clone, Serialize)]
pub struct StartEgressResponse {
    pub session_id: String,
    pub room_id: String,
    pub format: OutputFormat,
    pub engine: EgressEngine,
    pub layout: EgressLayout,
    pub destination_path: String,
    pub ffmpeg_mock: bool,
}

/// Response body for `GET /api/egress`.
#[derive(Debug, Clone, Serialize)]
pub struct EgressSummaryResponse {
    pub enabled: bool,
    pub active_recordings: usize,
}

/// Builds the Axum router mounted at `/api/egress`.
pub fn create_egress_router(state: EgressApiState) -> Router {
    Router::new()
        .route("/", get(summary_handler))
        .route("/start", post(start_handler))
        .route("/stop", post(stop_handler))
        .route("/{session_id}", get(status_handler))
        .with_state(state)
}

async fn summary_handler(
    State(state): State<EgressApiState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    (
        StatusCode::OK,
        Json(serde_json::json!(EgressSummaryResponse {
            enabled: state.enabled,
            active_recordings: state.manager.active_session_count(),
        })),
    )
}

async fn start_handler(
    State(state): State<EgressApiState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<StartEgressRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    if !state.enabled {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Egress recording is disabled. Set egress.enabled = true or ALVIO_EGRESS_ENABLED=true."
            })),
        );
    }

    let requested_engine = match req
        .engine
        .as_deref()
        .unwrap_or("auto")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "auto" => EgressEngine::Auto,
        "native" | "native_webm" => EgressEngine::NativeWebm,
        "ffmpeg" => EgressEngine::Ffmpeg,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("Unsupported egress engine '{other}': expected auto, native_webm, or ffmpeg")
                })),
            );
        }
    };

    let layout = match req
        .layout
        .as_deref()
        .unwrap_or("single")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "single" => EgressLayout::Single,
        "grid" => EgressLayout::Grid,
        "speaker" => EgressLayout::Speaker,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("Unsupported egress layout '{other}': expected single, grid, or speaker")
                })),
            );
        }
    };

    let default_fmt = if requested_engine == EgressEngine::NativeWebm {
        "webm"
    } else {
        "webm"
    };
    let format = match req
        .format
        .as_deref()
        .unwrap_or(default_fmt)
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" => OutputFormat::Mp4,
        "webm" => OutputFormat::WebM,
        "hls" | "m3u8" => OutputFormat::Hls,
        "rtmp" | "flv" => OutputFormat::Rtmp,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("Unsupported egress format '{other}': expected webm, mp4, hls, or rtmp")
                })),
            );
        }
    };

    let rtmp_url = if format == OutputFormat::Rtmp {
        let Some(url) = req.rtmp_url.as_deref().filter(|u| validate_rtmp_url(u)) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "RTMP format requires a valid rtmp:// or rtmps:// rtmp_url"
                })),
            );
        };
        Some(url.trim().to_string())
    } else {
        None
    };

    let grid_slots = req.grid_slots.unwrap_or(4).clamp(1, 9);
    let width = req.width.unwrap_or(1280).clamp(320, 3840);
    let height = req.height.unwrap_or(720).clamp(240, 2160);

    let room_id = match RoomId::try_new_url_safe(req.room_id.trim()) {
        Ok(id) => id,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("Invalid room_id: {e}")
                })),
            );
        }
    };

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let destination_path = if let Some(ref url) = rtmp_url {
        url.clone()
    } else if let Some(raw_dest) = req.destination_path.filter(|p| !p.trim().is_empty()) {
        match validate_dest_path(raw_dest.trim()) {
            Ok(safe) => safe,
            Err(msg) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": msg })),
                );
            }
        }
    } else {
        format!("{}/{}.{}", room_id.as_str(), stamp, format.extension())
    };

    let config = RecordingConfig {
        room_id: room_id.clone(),
        format,
        destination_path: destination_path.clone(),
        record_audio: req.record_audio,
        record_video: req.record_video,
        engine: requested_engine,
        layout,
        grid_slots,
        width,
        height,
    };

    let (session_id, tap) = match state.manager.start_recording(config) {
        Ok(res) => res,
        Err(alvio_egress::EgressError::SessionAlreadyActive(r)) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": format!("Recording session already active for room '{r}'")
                })),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            );
        }
    };

    let Some(rx) = state.manager.take_receiver(&session_id) else {
        let _ = state.manager.stop_recording(&session_id);
        state.emit_webhook(WebhookEvent::egress_failed(
            &session_id,
            &room_id,
            "Failed to claim MediaTap receiver",
        ));
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Failed to claim MediaTap receiver" })),
        );
    };

    let worker = match LiveEgressWorker::spawn_with_options(
        session_id.clone(),
        format,
        destination_path.clone(),
        req.record_audio,
        req.record_video,
        EgressWorkerOptions {
            engine: requested_engine,
            layout,
            grid_slots,
            width,
            height,
            audio_pt: 111,
            video_pt: 96,
            rtmp_url,
        },
        rx,
        Arc::clone(state.manager.storage()),
    ) {
        Ok(w) => w,
        Err(e) => {
            let _ = state.manager.stop_recording(&session_id);
            state.emit_webhook(WebhookEvent::egress_failed(
                &session_id,
                &room_id,
                &e.to_string(),
            ));
            warn!(%session_id, %room_id, error = %e, "Failed to spawn LiveEgressWorker");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            );
        }
    };

    let ffmpeg_mock = worker.is_mock();
    let active_engine = worker.active_engine();
    let active_layout = worker.active_layout();
    state.workers.insert(session_id.clone(), worker);
    state
        .session_rooms
        .insert(session_id.clone(), room_id.clone());
    state.media_engine.attach_egress_tap(&room_id, tap);
    get_metrics().recordings_active.store(
        state.manager.active_session_count() as u64,
        Ordering::Relaxed,
    );
    state.emit_webhook(WebhookEvent::recording_started(
        &session_id,
        &room_id,
        &destination_path,
    ));

    info!(
        %session_id,
        %room_id,
        %destination_path,
        ?active_engine,
        ?active_layout,
        ffmpeg_mock,
        "Egress recording started"
    );

    (
        StatusCode::CREATED,
        Json(serde_json::json!(StartEgressResponse {
            session_id,
            room_id: room_id.to_string(),
            format,
            engine: active_engine,
            layout: active_layout,
            destination_path,
            ffmpeg_mock,
        })),
    )
}

async fn stop_handler(
    State(state): State<EgressApiState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    Json(req): Json<StopEgressRequest>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }

    let output = match state.manager.stop_recording(&req.session_id) {
        Ok(out) => out,
        Err(alvio_egress::EgressError::SessionNotFound(id)) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "error": format!("Recording session '{id}' not found")
                })),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            );
        }
    };

    if let Some((_, room_id)) = state.session_rooms.remove(&req.session_id) {
        state.media_engine.detach_egress_tap(&room_id);
    }

    if let Some((_, worker)) = state.workers.remove(&req.session_id) {
        if let Err(e) = worker.finish().await {
            warn!(session = %req.session_id, error = %e, "LiveEgressWorker finished with error");
            state.emit_webhook(WebhookEvent::egress_failed(
                &req.session_id,
                &output.room_id,
                &e.to_string(),
            ));
            get_metrics().recordings_active.store(
                state.manager.active_session_count() as u64,
                Ordering::Relaxed,
            );
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            );
        }
    }

    get_metrics().recordings_active.store(
        state.manager.active_session_count() as u64,
        Ordering::Relaxed,
    );
    state.emit_webhook(WebhookEvent::recording_completed(
        &output.session_id,
        &output.room_id,
        output.duration_secs,
        output.bytes_captured,
        output.packets_captured,
    ));

    (StatusCode::OK, Json(serde_json::json!(output)))
}

async fn status_handler(
    State(state): State<EgressApiState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(err) = require_admin_auth(&state.auth, &headers, &query) {
        return err;
    }
    match state.manager.status(&session_id) {
        Some(status) => (StatusCode::OK, Json(serde_json::json!(status))),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": format!("Recording session '{session_id}' not found")
            })),
        ),
    }
}
