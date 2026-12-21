//! Opt-in REST API wiring `alvio-egress` (`RecordingManager` + `LiveEgressWorker`) into `alvio-relay`.

use crate::media::SfuMediaEngine;
use alvio_core::RoomId;
use alvio_egress::{LiveEgressWorker, OutputFormat, RecordingConfig, RecordingManager};
use alvio_hooks::{WebhookDispatcher, WebhookEvent};
use alvio_observe::get_metrics;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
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
        Self {
            enabled,
            manager,
            media_engine,
            webhooks,
            workers: Arc::new(DashMap::new()),
            session_rooms: Arc::new(DashMap::new()),
        }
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

/// Request body for `POST /api/egress/start`.
#[derive(Debug, Clone, Deserialize)]
pub struct StartEgressRequest {
    pub room_id: String,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub destination_path: Option<String>,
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

async fn summary_handler(State(state): State<EgressApiState>) -> impl IntoResponse {
    Json(EgressSummaryResponse {
        enabled: state.enabled,
        active_recordings: state.manager.active_session_count(),
    })
}

async fn start_handler(
    State(state): State<EgressApiState>,
    Json(req): Json<StartEgressRequest>,
) -> impl IntoResponse {
    if !state.enabled {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Egress recording is disabled. Set egress.enabled = true or ALVIO_EGRESS_ENABLED=true."
            })),
        );
    }

    let format = match req
        .format
        .as_deref()
        .unwrap_or("mp4")
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" => OutputFormat::Mp4,
        "webm" => OutputFormat::WebM,
        "hls" | "m3u8" => OutputFormat::Hls,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("Unsupported egress format '{other}': expected mp4, webm, or hls")
                })),
            );
        }
    };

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
    let destination_path = req
        .destination_path
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| format!("{}/{}.{}", room_id.as_str(), stamp, format.extension()));

    let config = RecordingConfig {
        room_id: room_id.clone(),
        format,
        destination_path: destination_path.clone(),
        record_audio: req.record_audio,
        record_video: req.record_video,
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

    let worker = match LiveEgressWorker::spawn(
        session_id.clone(),
        format,
        destination_path.clone(),
        req.record_audio,
        req.record_video,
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

    info!(%session_id, %room_id, %destination_path, ffmpeg_mock, "Egress recording started");

    (
        StatusCode::CREATED,
        Json(serde_json::json!(StartEgressResponse {
            session_id,
            room_id: room_id.to_string(),
            format,
            destination_path,
            ffmpeg_mock,
        })),
    )
}

async fn stop_handler(
    State(state): State<EgressApiState>,
    Json(req): Json<StopEgressRequest>,
) -> impl IntoResponse {
    if let Some((_, room_id)) = state.session_rooms.remove(&req.session_id) {
        state.media_engine.detach_egress_tap(&room_id);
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

    if let Some((_, worker)) = state.workers.remove(&req.session_id) {
        if let Err(e) = worker.finish().await {
            warn!(session = %req.session_id, error = %e, "LiveEgressWorker finished with error");
            state.emit_webhook(WebhookEvent::egress_failed(
                &req.session_id,
                &output.room_id,
                &e.to_string(),
            ));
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
) -> impl IntoResponse {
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
