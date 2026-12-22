use alvio_core::AlvioConfig;
use alvio_egress::RecordingManager;
use alvio_hooks::WebhookDispatcher;
use alvio_relay::{build_relay_app, SfuMediaEngine};
use alvio_signal::{AuthVerifier, RoomRegistry};
use alvio_storage::LocalStorage;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn http_get_status(addr: &str, path: &str) -> u16 {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = String::new();
    stream.read_to_string(&mut buf).await.unwrap();
    let status_line = buf.lines().next().unwrap_or("");
    status_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("0")
        .parse()
        .unwrap_or(0)
}

async fn spawn_test_server(mut config: AlvioConfig) -> String {
    let media_engine = SfuMediaEngine::bind("127.0.0.1:0".parse().unwrap(), None)
        .await
        .unwrap();
    let registry = RoomRegistry::new(config.room.max_peers_per_room);
    media_engine.set_signaling_registry(registry.clone());
    let webhooks = WebhookDispatcher::new(&config.webhooks);
    media_engine.set_webhooks(webhooks.clone());

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_dir = std::env::temp_dir().join(format!("alvio_smoke_{stamp}"));
    let storage = Arc::new(LocalStorage::new(tmp_dir));
    let rec_mgr = Arc::new(RecordingManager::new(storage));
    let auth = Arc::new(AuthVerifier::from_config(&config.auth).unwrap());
    config.egress.enabled = true;

    let (app, _egress_state) =
        build_relay_app(&config, registry, media_engine, rec_mgr, webhooks, auth);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr.to_string()
}

#[tokio::test]
async fn test_relay_router_no_overlapping_routes_and_endpoints_ok() {
    let addr = spawn_test_server(AlvioConfig::default()).await;

    for path in [
        "/health",
        "/ready",
        "/metrics",
        "/api/rooms",
        "/api/egress",
        "/api/sfu/stats",
    ] {
        let status = http_get_status(&addr, path).await;
        assert_eq!(status, 200, "unexpected status {status} on {path}");
    }
}

#[tokio::test]
async fn test_relay_api_enforces_jwt_auth() {
    let mut cfg = AlvioConfig::default();
    cfg.auth.provider = "jwt".to_string();
    cfg.auth.secret_key = Some("smoke-test-secret".to_string());
    let addr = spawn_test_server(cfg).await;

    for path in ["/api/rooms", "/api/egress", "/api/sfu/stats", "/metrics"] {
        let status = http_get_status(&addr, path).await;
        assert_eq!(status, 401, "expected 401 on {path}, got {status}");
    }

    assert_eq!(http_get_status(&addr, "/health").await, 200);
}
