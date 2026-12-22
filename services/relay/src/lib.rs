pub mod egress_api;
pub mod media;
pub mod rooms_api;

use alvio_core::AlvioConfig;
use alvio_egress::RecordingManager;
use alvio_hooks::WebhookDispatcher;
use alvio_signal::{create_signaling_routes_without_health, AuthVerifier, RoomRegistry};
use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use std::collections::HashMap;
use std::sync::Arc;

pub use egress_api::{create_egress_router, EgressApiState};
pub use media::{SfuEngineStats, SfuMediaEngine};
pub use rooms_api::{create_rooms_router, RoomsApiState};

/// Builds the complete `alvio-relay` HTTP/WS router without overlapping `/health` or `/ready` routes.
pub fn build_relay_app(
    config: &AlvioConfig,
    registry: RoomRegistry,
    media_engine: SfuMediaEngine,
    recording_manager: Arc<RecordingManager>,
    webhooks: WebhookDispatcher,
    auth_verifier: Arc<AuthVerifier>,
) -> (Router, EgressApiState) {
    let media_addr = media_engine.local_addr();
    let media_bridge: Arc<dyn alvio_signal::MediaBridge> = Arc::new(media_engine.clone());

    let signaling_app = create_signaling_routes_without_health(
        registry.clone(),
        config.server.node_id.clone(),
        Some(Arc::clone(&media_bridge)),
        Arc::clone(&auth_verifier),
    );

    let egress_state = EgressApiState::with_auth(
        config.egress.enabled,
        Arc::clone(&recording_manager),
        media_engine.clone(),
        webhooks,
        Arc::clone(&auth_verifier),
    );
    let egress_router = create_egress_router(egress_state.clone());

    let rooms_state = RoomsApiState::new(
        registry.clone(),
        media_engine.clone(),
        recording_manager,
        Arc::clone(&auth_verifier),
        config.auth.secret_key.clone(),
        config.server.node_id.clone(),
    );
    let rooms_router = create_rooms_router(rooms_state);

    let stats_engine = media_engine.clone();
    let stats_auth = Arc::clone(&auth_verifier);
    let metrics_auth = Arc::clone(&auth_verifier);

    let mut app = signaling_app
        .nest("/api/egress", egress_router)
        .nest("/api", rooms_router)
        .route(
            "/api/sfu/stats",
            get(
                move |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| {
                    let engine = stats_engine.clone();
                    let verifier = Arc::clone(&stats_auth);
                    async move {
                        if let Err(err) = rooms_api::require_admin_auth(&verifier, &headers, &query)
                        {
                            return err;
                        }
                        (StatusCode::OK, Json(serde_json::json!(engine.stats())))
                    }
                },
            ),
        )
        .route(
            "/metrics",
            get(
                move |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| {
                    let verifier = Arc::clone(&metrics_auth);
                    async move {
                        if let Err(err) = rooms_api::require_admin_auth(&verifier, &headers, &query)
                        {
                            return err.into_response();
                        }
                        alvio_observe::metrics_handler().await.into_response()
                    }
                },
            ),
        )
        .route("/health", get(alvio_observe::health_handler))
        .route("/ready", get(alvio_observe::ready_handler));

    if config.ingress.enabled {
        let bearer = config
            .ingress
            .bearer_token
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                if config.auth.provider == "api_key" {
                    config.auth.secret_key.clone()
                } else {
                    None
                }
            });

        let whip_state = alvio_ingress::WhipState::new(
            alvio_ingress::WhipRegistry::new(),
            registry.clone(),
            media_addr,
            bearer.clone(),
        )
        .with_media_bridge(Arc::clone(&media_bridge));

        let whep_state = alvio_ingress::WhepState::new(
            alvio_ingress::WhipRegistry::new(),
            registry,
            media_addr,
            bearer,
        )
        .with_media_bridge(media_bridge);

        app = app
            .nest("/whip", alvio_ingress::create_whip_router(whip_state))
            .nest("/whep", alvio_ingress::create_whep_router(whep_state));
    }

    (app, egress_state)
}
