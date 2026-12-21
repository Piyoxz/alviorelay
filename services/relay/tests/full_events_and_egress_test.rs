use alvio_core::{PeerId, RoomId, StreamKind, StreamLayer, TrackId, WebhooksConfig};
use alvio_egress::{RecordingManager, RecordingOutput};
use alvio_hooks::{WebhookDispatcher, WebhookEvent, WebhookEventType, WebhookSigner};
use alvio_observe::get_metrics;
use alvio_protocol::TrackInfo;
use alvio_relay::{create_egress_router, EgressApiState, SfuMediaEngine};
use alvio_signal::{MediaBridge, RoomRegistry};
use alvio_storage::LocalStorage;
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Router,
};
use parking_lot::Mutex;
use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::media::{Direction, MediaKind, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{RtpWrite, SeqNo, Ssrc};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

struct TestPeer {
    rtc: Rtc,
    socket: UdpSocket,
    local_addr: SocketAddr,
    mid: Mid,
    connected: bool,
    rtp_received: usize,
}

impl TestPeer {
    async fn new_with_direction(
        dir: Direction,
    ) -> (
        Self,
        str0m::change::SdpOffer,
        str0m::change::SdpPendingOffer,
    ) {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind udp");
        let local_addr = socket.local_addr().expect("local addr");

        let mut rtc = Rtc::builder().set_rtp_mode(true).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local_addr, "udp").expect("host candidate"));

        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Audio, dir, None, None, None);
        let (offer, pending) = change.apply().expect("sdp offer");

        (
            Self {
                rtc,
                socket,
                local_addr,
                mid,
                connected: false,
                rtp_received: 0,
            },
            offer,
            pending,
        )
    }

    async fn drain_outputs(&mut self) {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(t)) => {
                    let _ = self.socket.send_to(&t.contents, t.destination).await;
                }
                Ok(Output::Event(Event::Connected)) => {
                    self.connected = true;
                }
                Ok(Output::Event(Event::RtpPacket(_))) => {
                    self.rtp_received += 1;
                }
                Ok(Output::Timeout(_)) | Err(_) => break,
                Ok(Output::Event(_)) => {}
            }
        }
    }

    async fn pump(&mut self, buf: &mut [u8]) {
        let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
        self.drain_outputs().await;

        loop {
            match self.socket.try_recv_from(buf) {
                Ok((len, src)) => {
                    if let Ok(contents) = (&buf[..len]).try_into() {
                        let receive = Receive {
                            proto: Protocol::Udp,
                            source: src,
                            destination: self.local_addr,
                            contents,
                        };
                        let _ = self
                            .rtc
                            .handle_input(Input::Receive(Instant::now(), receive));
                        self.drain_outputs().await;
                    }
                }
                Err(_) => break,
            }
        }
    }
}

#[derive(Clone)]
struct HookReceiverState {
    signer: WebhookSigner,
    events: Arc<Mutex<Vec<WebhookEventType>>>,
}

async fn webhook_receiver_handler(
    State(state): State<HookReceiverState>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let ts_str = headers
        .get("Alvio-Timestamp")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let ts: u64 = match ts_str.parse() {
        Ok(v) => v,
        Err(_) => return StatusCode::BAD_REQUEST,
    };
    let sig = headers
        .get("Alvio-Signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    if state
        .signer
        .verify(ts, &body, sig, Some(WebhookSigner::DEFAULT_TOLERANCE_SECS))
        .is_err()
    {
        return StatusCode::UNAUTHORIZED;
    }

    let event: WebhookEvent = match serde_json::from_slice(&body) {
        Ok(e) => e,
        Err(_) => return StatusCode::BAD_REQUEST,
    };
    state.events.lock().push(event.event);
    StatusCode::OK
}

async fn http_post_json(addr: SocketAddr, path: &str, json_body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).await.expect("tcp connect");
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
        json_body.len()
    );
    stream.write_all(req.as_bytes()).await.expect("write req");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read resp");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    (status, body.to_string())
}

#[tokio::test]
async fn test_full_events_webhooks_and_zero_lag_egress() {
    let secret = "test-webhook-secret-xyz";
    let received_events: Arc<Mutex<Vec<WebhookEventType>>> = Arc::new(Mutex::new(Vec::new()));
    let hook_state = HookReceiverState {
        signer: WebhookSigner::new(secret).unwrap(),
        events: Arc::clone(&received_events),
    };
    let hook_app = Router::new()
        .route("/webhook", post(webhook_receiver_handler))
        .with_state(hook_state);
    let hook_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hook_addr = hook_listener.local_addr().unwrap();
    let hook_server = tokio::spawn(async move {
        axum::serve(hook_listener, hook_app).await.unwrap();
    });

    let webhook_cfg = WebhooksConfig {
        enabled: true,
        endpoint_url: Some(format!("http://{hook_addr}/webhook")),
        secret: Some(secret.to_string()),
    };
    let webhooks = WebhookDispatcher::new(&webhook_cfg);

    let engine = SfuMediaEngine::bind("127.0.0.1:0".parse().unwrap(), None)
        .await
        .expect("bind SFU engine");
    engine.set_webhooks(webhooks.clone());
    engine.set_signaling_registry(RoomRegistry::new(10));
    let media_handle = engine.spawn_media_loop();

    let tmp_dir = std::env::temp_dir().join(format!(
        "alvio_full_egress_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let storage = Arc::new(LocalStorage::new(&tmp_dir));
    let manager = Arc::new(RecordingManager::new(storage));

    let egress_state =
        EgressApiState::new(true, Arc::clone(&manager), engine.clone(), webhooks.clone());
    let egress_app = Router::new().nest("/api/egress", create_egress_router(egress_state));
    let egress_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let egress_addr = egress_listener.local_addr().unwrap();
    let egress_server = tokio::spawn(async move {
        axum::serve(egress_listener, egress_app).await.unwrap();
    });

    // Disabled egress router must return 503 and leave has_active_taps == false.
    let disabled_state = EgressApiState::new(false, Arc::clone(&manager), engine.clone(), webhooks);
    let disabled_app = Router::new().nest("/api/egress", create_egress_router(disabled_state));
    let disabled_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let disabled_addr = disabled_listener.local_addr().unwrap();
    let disabled_server = tokio::spawn(async move {
        axum::serve(disabled_listener, disabled_app).await.unwrap();
    });
    let (dis_status, _) = http_post_json(
        disabled_addr,
        "/api/egress/start",
        r#"{"room_id":"full-room-1","format":"webm"}"#,
    )
    .await;
    assert_eq!(dis_status, 503);
    assert!(!engine.has_active_taps());

    // 1. Join Alice & Bob and publish a track -> RoomCreated, PeerJoined, TrackPublished.
    let room_id = RoomId::from("full-room-1");
    let pub_id = PeerId::from("alice");
    let sub_id = PeerId::from("bob");
    let track_id = TrackId::from("trk-alice-audio");
    let track = TrackInfo {
        id: track_id.clone(),
        peer_id: pub_id.clone(),
        kind: StreamKind::Audio,
        source: "microphone".to_string(),
        layers: vec![StreamLayer::High],
    };

    engine.on_peer_joined_info(&room_id, &pub_id, "Alice", Some("{\"role\":\"host\"}"));
    engine.on_peer_joined_info(&room_id, &sub_id, "Bob", None);
    engine.on_track_published(&room_id, &pub_id, &track);

    // 2. Start recording via REST API -> RecordingStarted, has_active_taps == true.
    let (start_status, start_body) = http_post_json(
        egress_addr,
        "/api/egress/start",
        r#"{"room_id":"full-room-1","format":"webm","record_audio":true,"record_video":false}"#,
    )
    .await;
    assert_eq!(start_status, 201, "start failed: {start_body}");
    let start_json: serde_json::Value = serde_json::from_str(&start_body).unwrap();
    let session_id = start_json["session_id"].as_str().unwrap().to_string();
    assert!(engine.has_active_taps());

    // 3. Connect real str0m publisher & subscriber over localhost UDP and relay SRTP.
    let (mut publisher, pub_offer, pub_pending) =
        TestPeer::new_with_direction(Direction::SendOnly).await;
    let pub_answer = SdpAnswer::from_sdp_string(
        &engine
            .on_offer(&room_id, &pub_id, &pub_offer.to_sdp_string())
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    publisher
        .rtc
        .sdp_api()
        .accept_answer(pub_pending, pub_answer)
        .unwrap();

    let (mut subscriber, sub_offer, sub_pending) =
        TestPeer::new_with_direction(Direction::RecvOnly).await;
    let sub_answer = SdpAnswer::from_sdp_string(
        &engine
            .on_offer(&room_id, &sub_id, &sub_offer.to_sdp_string())
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    subscriber
        .rtc
        .sdp_api()
        .accept_answer(sub_pending, sub_answer)
        .unwrap();

    let mut buf = [0u8; 2048];
    let conn_deadline = Instant::now() + Duration::from_secs(5);
    while (!publisher.connected || !subscriber.connected) && Instant::now() < conn_deadline {
        publisher.pump(&mut buf).await;
        subscriber.pump(&mut buf).await;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(publisher.connected && subscriber.connected);

    let pub_ssrc = {
        let mut direct = publisher.rtc.direct_api();
        if let Some(existing) = direct.stream_tx_by_mid(publisher.mid, None) {
            existing.ssrc()
        } else {
            let fallback = Ssrc::from(0x1122_3344);
            direct.declare_stream_tx(fallback, None, publisher.mid, None);
            fallback
        }
    };

    let baseline_in = engine.stats().packets_in;
    let baseline_out = engine.stats().packets_out;
    let payload: Arc<[u8]> = Arc::from([0xF8u8, 0xFF, 0xFE, 0x01, 0x02, 0x03]);
    let send_deadline = Instant::now() + Duration::from_secs(5);
    let mut seq = 1u64;
    let mut ts = 0u32;

    while (engine.stats().packets_in <= baseline_in
        || engine.stats().packets_out <= baseline_out
        || subscriber.rtp_received == 0)
        && Instant::now() < send_deadline
    {
        if let Some(stream) = publisher.rtc.direct_api().stream_tx(&pub_ssrc) {
            stream.write_rtp(RtpWrite::new(
                Pt::from(111u8),
                SeqNo::from(seq),
                ts,
                Instant::now(),
                Arc::clone(&payload),
            ));
            seq += 1;
            ts = ts.wrapping_add(960);
        }
        publisher.pump(&mut buf).await;
        subscriber.pump(&mut buf).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let stats = engine.stats();
    assert!(stats.packets_in > baseline_in);
    assert!(stats.packets_out > baseline_out);
    assert!(subscriber.rtp_received > 0);

    // 4. Stop recording -> RecordingOutput captured packets > 0, tap detached, RecordingCompleted.
    let (stop_status, stop_body) = http_post_json(
        egress_addr,
        "/api/egress/stop",
        &format!(r#"{{"session_id":"{session_id}"}}"#),
    )
    .await;
    assert_eq!(stop_status, 200, "stop failed: {stop_body}");
    let output: RecordingOutput = serde_json::from_str(&stop_body).unwrap();
    assert!(
        output.packets_captured > 0,
        "expected tap to capture packets"
    );
    assert!(output.bytes_captured > 0, "expected tap to capture bytes");
    assert!(!engine.has_active_taps());
    assert_eq!(get_metrics().recordings_active.load(Ordering::Relaxed), 0);

    // 5. Unpublish & leave -> TrackUnpublished, PeerLeft, RoomDestroyed.
    engine.on_track_unpublished(&room_id, &pub_id, &track_id);
    engine.on_peer_left_reason(&room_id, &pub_id, "voluntary_leave");
    engine.on_peer_left_reason(&room_id, &sub_id, "disconnected");

    let cleaned = engine.stats();
    assert_eq!(cleaned.active_peers, 0);
    assert_eq!(cleaned.active_rooms, 0);

    // 6. Wait for all 8 HMAC-verified webhook events to arrive.
    let expected = [
        WebhookEventType::RoomCreated,
        WebhookEventType::PeerJoined,
        WebhookEventType::TrackPublished,
        WebhookEventType::RecordingStarted,
        WebhookEventType::RecordingCompleted,
        WebhookEventType::TrackUnpublished,
        WebhookEventType::PeerLeft,
        WebhookEventType::RoomDestroyed,
    ];
    let hook_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let missing = {
            let guard = received_events.lock();
            expected.iter().any(|ev| !guard.contains(ev))
        };
        if !missing || Instant::now() >= hook_deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    let got = received_events.lock().clone();
    for ev in &expected {
        assert!(
            got.contains(ev),
            "missing verified webhook event {ev:?}; got {got:?}"
        );
    }

    media_handle.abort();
    egress_server.abort();
    disabled_server.abort();
    hook_server.abort();
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}
