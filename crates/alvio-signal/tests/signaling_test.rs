use alvio_core::{AuthConfig, RoomId, StreamKind, StreamLayer};
use alvio_protocol::{PeerRole, SignalEnvelope, SignalMessage};
use alvio_signal::{
    create_signaling_router, create_signaling_router_with_config, AlvioJwtClaims, AuthVerifier,
    RoomRegistry,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};

#[tokio::test]
async fn test_full_signaling_lifecycle() {
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router(registry, "test-node".to_string());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let ws_url = format!("ws://{addr}/ws");

    let (ws_stream1, _) = connect_async(&ws_url)
        .await
        .expect("Client 1 should connect");
    let (mut write1, mut read1) = ws_stream1.split();

    let first_msg = read1.next().await.unwrap().unwrap();
    let ack_env = SignalEnvelope::from_json(first_msg.to_text().unwrap()).unwrap();
    let alice_peer_id = match ack_env.body {
        SignalMessage::Ack { peer_id, node_id } => {
            assert_eq!(node_id, "test-node");
            peer_id
        }
        other => panic!("Expected Ack, got {other:?}"),
    };

    let join_msg = SignalEnvelope::new(SignalMessage::Join {
        room_id: RoomId::from("room-alpha"),
        peer_name: "Alice".to_string(),
        metadata: None,
    });
    write1
        .send(Message::Text(join_msg.to_json().unwrap().into()))
        .await
        .unwrap();

    let room_joined_msg = read1.next().await.unwrap().unwrap();
    let joined_env = SignalEnvelope::from_json(room_joined_msg.to_text().unwrap()).unwrap();
    match joined_env.body {
        SignalMessage::RoomJoined {
            room_id,
            self_peer_id,
            peers,
            active_tracks,
        } => {
            assert_eq!(room_id.as_str(), "room-alpha");
            assert_eq!(self_peer_id, alice_peer_id);
            assert_eq!(peers.len(), 1);
            assert_eq!(active_tracks.len(), 0);
        }
        other => panic!("Expected RoomJoined, got {other:?}"),
    }

    let state1_msg = read1.next().await.unwrap().unwrap();
    let state1_env = SignalEnvelope::from_json(state1_msg.to_text().unwrap()).unwrap();
    assert!(matches!(
        state1_env.body,
        SignalMessage::RoomStateUpdated {
            locked: false,
            lobby_enabled: false
        }
    ));

    let (ws_stream2, _) = connect_async(&ws_url)
        .await
        .expect("Client 2 should connect");
    let (mut write2, mut read2) = ws_stream2.split();

    let ack2_msg = read2.next().await.unwrap().unwrap();
    let ack2_env = SignalEnvelope::from_json(ack2_msg.to_text().unwrap()).unwrap();
    let bob_peer_id = match ack2_env.body {
        SignalMessage::Ack { peer_id, .. } => peer_id,
        other => panic!("Expected Ack for Bob, got {other:?}"),
    };

    let join2_msg = SignalEnvelope::new(SignalMessage::Join {
        room_id: RoomId::from("room-alpha"),
        peer_name: "Bob".to_string(),
        metadata: None,
    });
    write2
        .send(Message::Text(join2_msg.to_json().unwrap().into()))
        .await
        .unwrap();

    let bob_joined = read2.next().await.unwrap().unwrap();
    let bob_joined_env = SignalEnvelope::from_json(bob_joined.to_text().unwrap()).unwrap();
    match bob_joined_env.body {
        SignalMessage::RoomJoined { peers, .. } => {
            assert_eq!(peers.len(), 2);
            assert!(peers.iter().any(|p| p.id == alice_peer_id));
            assert!(peers.iter().any(|p| p.id == bob_peer_id));
        }
        other => panic!("Expected RoomJoined for Bob, got {other:?}"),
    }

    let bob_state_msg = read2.next().await.unwrap().unwrap();
    let bob_state_env = SignalEnvelope::from_json(bob_state_msg.to_text().unwrap()).unwrap();
    assert!(matches!(
        bob_state_env.body,
        SignalMessage::RoomStateUpdated {
            locked: false,
            lobby_enabled: false
        }
    ));

    let peer_joined_msg = read1.next().await.unwrap().unwrap();
    let peer_joined_env = SignalEnvelope::from_json(peer_joined_msg.to_text().unwrap()).unwrap();
    match peer_joined_env.body {
        SignalMessage::PeerJoined { peer } => {
            assert_eq!(peer.id, bob_peer_id);
            assert_eq!(peer.name, "Bob");
        }
        other => panic!("Expected PeerJoined on Alice, got {other:?}"),
    }

    let pub_track = SignalEnvelope::new(SignalMessage::PublishTrack {
        kind: StreamKind::Video,
        source: "camera".to_string(),
        layers: vec![StreamLayer::Low, StreamLayer::High],
    });
    write1
        .send(Message::Text(pub_track.to_json().unwrap().into()))
        .await
        .unwrap();

    let alice_track_pub = read1.next().await.unwrap().unwrap();
    let alice_track_env = SignalEnvelope::from_json(alice_track_pub.to_text().unwrap()).unwrap();
    let track_id = match alice_track_env.body {
        SignalMessage::TrackPublished { track } => {
            assert_eq!(track.peer_id, alice_peer_id);
            assert_eq!(track.kind, StreamKind::Video);
            track.id
        }
        other => panic!("Expected TrackPublished for Alice, got {other:?}"),
    };

    let bob_track_msg = read2.next().await.unwrap().unwrap();
    let bob_track_env = SignalEnvelope::from_json(bob_track_msg.to_text().unwrap()).unwrap();
    match bob_track_env.body {
        SignalMessage::TrackPublished { track } => {
            assert_eq!(track.id, track_id);
            assert_eq!(track.peer_id, alice_peer_id);
        }
        other => panic!("Expected TrackPublished broadcast on Bob, got {other:?}"),
    }

    let leave_msg = SignalEnvelope::new(SignalMessage::Leave);
    write2
        .send(Message::Text(leave_msg.to_json().unwrap().into()))
        .await
        .unwrap();

    let left_msg = read1.next().await.unwrap().unwrap();
    let left_env = SignalEnvelope::from_json(left_msg.to_text().unwrap()).unwrap();
    match left_env.body {
        SignalMessage::PeerLeft { peer_id, reason } => {
            assert_eq!(peer_id, bob_peer_id);
            assert_eq!(reason, "voluntary_leave");
        }
        other => panic!("Expected PeerLeft on Alice, got {other:?}"),
    }
}

#[tokio::test]
async fn test_live_caption_broadcast_between_peers() {
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router(registry, "caption-node".to_string());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let ws_url = format!("ws://{addr}/ws");
    let (ws1, _) = connect_async(&ws_url).await.unwrap();
    let (mut w1, mut r1) = ws1.split();
    let alice_ack =
        SignalEnvelope::from_json(r1.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    let alice_id = match alice_ack.body {
        SignalMessage::Ack { peer_id, .. } => peer_id,
        other => panic!("Expected Ack, got {other:?}"),
    };
    w1.send(Message::Text(
        SignalEnvelope::new(SignalMessage::Join {
            room_id: RoomId::from("room-cc"),
            peer_name: "Alice".to_string(),
            metadata: None,
        })
        .to_json()
        .unwrap()
        .into(),
    ))
    .await
    .unwrap();
    let _ = r1.next().await.unwrap().unwrap();
    let _ = r1.next().await.unwrap().unwrap();

    let (ws2, _) = connect_async(&ws_url).await.unwrap();
    let (mut w2, mut r2) = ws2.split();
    let _ = r2.next().await.unwrap().unwrap();
    w2.send(Message::Text(
        SignalEnvelope::new(SignalMessage::Join {
            room_id: RoomId::from("room-cc"),
            peer_name: "Bob".to_string(),
            metadata: None,
        })
        .to_json()
        .unwrap()
        .into(),
    ))
    .await
    .unwrap();
    let _ = r2.next().await.unwrap().unwrap();
    let _ = r2.next().await.unwrap().unwrap();

    w1.send(Message::Text(
        SignalEnvelope::new(SignalMessage::Caption {
            text: "Halo tim, suara aman?".to_string(),
            language: "id-ID".to_string(),
            is_final: true,
        })
        .to_json()
        .unwrap()
        .into(),
    ))
    .await
    .unwrap();

    let cc_msg = r2.next().await.unwrap().unwrap();
    let cc_env = SignalEnvelope::from_json(cc_msg.to_text().unwrap()).unwrap();
    match cc_env.body {
        SignalMessage::CaptionReceived {
            peer_id,
            peer_name,
            text,
            language,
            is_final,
            timestamp_ms,
        } => {
            assert_eq!(peer_id, alice_id);
            assert_eq!(peer_name, "Alice");
            assert_eq!(text, "Halo tim, suara aman?");
            assert_eq!(language, "id-ID");
            assert!(is_final);
            assert!(timestamp_ms > 0);
        }
        other => panic!("Expected CaptionReceived on Bob, got {other:?}"),
    }
}

async fn connect_ws(
    url: &str,
) -> (
    futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        Message,
    >,
    futures_util::stream::SplitStream<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    >,
    alvio_core::PeerId,
) {
    let (ws, _) = connect_async(url).await.unwrap();
    let (w, mut r) = ws.split();
    let ack =
        SignalEnvelope::from_json(r.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    let peer_id = match ack.body {
        SignalMessage::Ack { peer_id, .. } => peer_id,
        other => panic!("Expected Ack, got {other:?}"),
    };
    (w, r, peer_id)
}

async fn send_msg(
    w: &mut futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        Message,
    >,
    msg: SignalMessage,
) {
    w.send(Message::Text(
        SignalEnvelope::new(msg).to_json().unwrap().into(),
    ))
    .await
    .unwrap();
}

async fn next_msg(
    r: &mut futures_util::stream::SplitStream<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    >,
) -> SignalMessage {
    let frame = r.next().await.unwrap().unwrap();
    SignalEnvelope::from_json(frame.to_text().unwrap())
        .unwrap()
        .body
}

async fn next_matching<F>(
    r: &mut futures_util::stream::SplitStream<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    >,
    mut pred: F,
) -> SignalMessage
where
    F: FnMut(&SignalMessage) -> bool,
{
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(3);
    loop {
        let msg = tokio::time::timeout_at(deadline, next_msg(r))
            .await
            .expect("timed out waiting for expected signaling message");
        if pred(&msg) {
            return msg;
        }
    }
}

#[tokio::test]
async fn test_jwt_auth_lobby_and_host_moderation() {
    let secret = "e2e-jwt-secret-key-2026";
    let auth_cfg = AuthConfig {
        provider: "jwt".to_string(),
        secret_key: Some(secret.to_string()),
    };
    let auth = Arc::new(AuthVerifier::from_config(&auth_cfg).unwrap());
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router_with_config(registry, "auth-node".to_string(), None, auth);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let ws_url = format!("ws://{addr}/ws");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let (mut w_unauth, mut r_unauth, _) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_unauth,
        SignalMessage::Join {
            room_id: RoomId::from("secure-room"),
            peer_name: "Intruder".to_string(),
            metadata: None,
        },
    )
    .await;
    match next_msg(&mut r_unauth).await {
        SignalMessage::Error { code, .. } => assert_eq!(code, "UNAUTHORIZED"),
        other => panic!("Expected UNAUTHORIZED, got {other:?}"),
    }

    let host_tok = AuthVerifier::sign_hs256(
        secret,
        &AlvioJwtClaims {
            sub: "u-host".to_string(),
            name: Some("Host".to_string()),
            room: Some("secure-room".to_string()),
            role: PeerRole::Host,
            exp: now + 3600,
            nbf: None,
            iss: None,
        },
    )
    .unwrap();
    let (mut w_host, mut r_host, host_id) = connect_ws(&format!("{ws_url}?token={host_tok}")).await;
    send_msg(
        &mut w_host,
        SignalMessage::Join {
            room_id: RoomId::from("secure-room"),
            peer_name: "Host".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;
    send_msg(
        &mut w_host,
        SignalMessage::SetLobbyEnabled { enabled: true },
    )
    .await;
    let _ = next_matching(&mut r_host, |m| {
        matches!(
            m,
            SignalMessage::RoomStateUpdated {
                lobby_enabled: true,
                ..
            }
        )
    })
    .await;

    let guest_tok = AuthVerifier::sign_hs256(
        secret,
        &AlvioJwtClaims {
            sub: "u-guest".to_string(),
            name: Some("Guest".to_string()),
            room: Some("secure-room".to_string()),
            role: PeerRole::Participant,
            exp: now + 3600,
            nbf: None,
            iss: None,
        },
    )
    .unwrap();
    let (mut w_guest, mut r_guest, guest_id) =
        connect_ws(&format!("{ws_url}?token={guest_tok}")).await;
    send_msg(
        &mut w_guest,
        SignalMessage::Join {
            room_id: RoomId::from("secure-room"),
            peer_name: "Guest".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::WaitingInLobby { .. })
    })
    .await;
    let _ = next_matching(
        &mut r_host,
        |m| matches!(m, SignalMessage::LobbyPeerWaiting { peer } if peer.id == guest_id),
    )
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::ApproveWaitingPeer {
            target_peer_id: guest_id.clone(),
        },
    )
    .await;
    let _ = next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(&mut w_host, SignalMessage::SetRoomLock { locked: true }).await;
    let _ = next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::RoomStateUpdated { locked: true, .. })
    })
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::MutePeer {
            target_peer_id: guest_id.clone(),
            kind: StreamKind::Audio,
        },
    )
    .await;
    match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::MuteRequested { .. })
    })
    .await
    {
        SignalMessage::MuteRequested { by_peer_id, kind } => {
            assert_eq!(by_peer_id, host_id);
            assert_eq!(kind, StreamKind::Audio);
        }
        other => panic!("Expected MuteRequested, got {other:?}"),
    }

    send_msg(
        &mut w_host,
        SignalMessage::KickPeer {
            target_peer_id: guest_id,
            reason: Some("meeting_ended".to_string()),
        },
    )
    .await;
    match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::PeerKicked { .. })
    })
    .await
    {
        SignalMessage::PeerKicked { reason } => assert_eq!(reason, "meeting_ended"),
        other => panic!("Expected PeerKicked, got {other:?}"),
    }
}

#[tokio::test]
async fn test_breakout_rooms_lifecycle_and_broadcast() {
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router(registry, "breakout-node".to_string());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let ws_url = format!("ws://{addr}/ws");

    let (mut w_host, mut r_host, _) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_host,
        SignalMessage::Join {
            room_id: RoomId::from("main-hall"),
            peer_name: "Host".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    let (mut w_bob, mut r_bob, bob_id) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_bob,
        SignalMessage::Join {
            room_id: RoomId::from("main-hall"),
            peer_name: "Bob".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::CreateBreakoutRooms {
            names: vec!["Kelompok A".to_string(), "Kelompok B".to_string()],
        },
    )
    .await;
    let bo_id = match next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::BreakoutRoomsUpdated { .. })
    })
    .await
    {
        SignalMessage::BreakoutRoomsUpdated { rooms, .. } => {
            assert_eq!(rooms.len(), 2);
            rooms[0].room_id.clone()
        }
        other => panic!("Expected BreakoutRoomsUpdated, got {other:?}"),
    };

    send_msg(
        &mut w_host,
        SignalMessage::AssignBreakoutPeer {
            target_peer_id: bob_id,
            breakout_room_id: bo_id.clone(),
        },
    )
    .await;
    match next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::MoveToRoom { .. })
    })
    .await
    {
        SignalMessage::MoveToRoom {
            target_room_id,
            reason,
            ..
        } => {
            assert_eq!(target_room_id, bo_id);
            assert_eq!(reason, "assigned_breakout");
        }
        other => panic!("Expected MoveToRoom, got {other:?}"),
    }

    send_msg(
        &mut w_bob,
        SignalMessage::Join {
            room_id: bo_id,
            peer_name: "Bob".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::BroadcastToBreakouts {
            message: "Sisa waktu 5 menit!".to_string(),
        },
    )
    .await;
    match next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::BreakoutAnnouncement { .. })
    })
    .await
    {
        SignalMessage::BreakoutAnnouncement {
            from_peer_name,
            message,
        } => {
            assert_eq!(from_peer_name, "Host");
            assert_eq!(message, "Sisa waktu 5 menit!");
        }
        other => panic!("Expected BreakoutAnnouncement, got {other:?}"),
    }

    send_msg(&mut w_host, SignalMessage::CloseBreakoutRooms).await;
    match next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::MoveToRoom { .. })
    })
    .await
    {
        SignalMessage::MoveToRoom {
            target_room_id,
            reason,
            ..
        } => {
            assert_eq!(target_room_id.as_str(), "main-hall");
            assert_eq!(reason, "breakout_closed");
        }
        other => panic!("Expected recall MoveToRoom, got {other:?}"),
    }
}

#[tokio::test]
async fn test_e2ee_chat_relay_and_whiteboard_snapshot_sync() {
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router(registry, "collab-node".to_string());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let ws_url = format!("ws://{addr}/ws");

    let (mut w_alice, mut r_alice, alice_id) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_alice,
        SignalMessage::Join {
            room_id: RoomId::from("collab-room"),
            peer_name: "Alice".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_alice, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    let (mut w_bob, mut r_bob, _) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_bob,
        SignalMessage::Join {
            room_id: RoomId::from("collab-room"),
            peer_name: "Bob".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(
        &mut w_alice,
        SignalMessage::EncryptedMessage {
            destination_peer_ids: vec![],
            key_id: "abcd1234".to_string(),
            iv_b64: "MDEyMzQ1Njc4OWFi".to_string(),
            ciphertext_b64: "Q0lQSEVSVEVYVC1URVNU".to_string(),
            sender_pub_key_b64: None,
        },
    )
    .await;
    match next_matching(&mut r_bob, |m| {
        matches!(m, SignalMessage::EncryptedMessageReceived { .. })
    })
    .await
    {
        SignalMessage::EncryptedMessageReceived {
            source_peer_id,
            key_id,
            iv_b64,
            ciphertext_b64,
            ..
        } => {
            assert_eq!(source_peer_id, alice_id);
            assert_eq!(key_id, "abcd1234");
            assert_eq!(iv_b64, "MDEyMzQ1Njc4OWFi");
            assert_eq!(ciphertext_b64, "Q0lQSEVSVEVYVC1URVNU");
        }
        other => panic!("Expected EncryptedMessageReceived, got {other:?}"),
    }

    for i in 1..=2 {
        send_msg(
            &mut w_alice,
            SignalMessage::WhiteboardUpdate {
                op_id: format!("op-{i}"),
                kind: "stroke".to_string(),
                payload: serde_json::json!({"points":[[i, i],[i+10, i+10]]}),
            },
        )
        .await;
    }
    let _ = next_matching(
        &mut r_bob,
        |m| matches!(m, SignalMessage::WhiteboardEvent { op } if op.id == "op-2"),
    )
    .await;

    let (mut w_charlie, mut r_charlie, _) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_charlie,
        SignalMessage::Join {
            room_id: RoomId::from("collab-room"),
            peer_name: "Charlie".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_charlie, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;
    send_msg(&mut w_charlie, SignalMessage::WhiteboardSyncRequest).await;
    match next_matching(&mut r_charlie, |m| {
        matches!(m, SignalMessage::WhiteboardSnapshot { .. })
    })
    .await
    {
        SignalMessage::WhiteboardSnapshot { ops } => {
            assert_eq!(ops.len(), 2);
            assert_eq!(ops[0].id, "op-1");
            assert_eq!(ops[1].id, "op-2");
        }
        other => panic!("Expected WhiteboardSnapshot, got {other:?}"),
    }
}

#[tokio::test]
async fn test_polls_spotlight_pins_lobby_chat_and_approved_peer_messaging() {
    let registry = RoomRegistry::new(10);
    let app = create_signaling_router(registry, "v04-node".to_string());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let ws_url = format!("ws://{addr}/ws");

    let (mut w_host, mut r_host, host_id) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_host,
        SignalMessage::Join {
            room_id: RoomId::from("v04-room"),
            peer_name: "Host".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::SetLobbyEnabled { enabled: true },
    )
    .await;
    let _ = next_matching(&mut r_host, |m| {
        matches!(
            m,
            SignalMessage::RoomStateUpdated {
                lobby_enabled: true,
                ..
            }
        )
    })
    .await;

    let (mut w_guest, mut r_guest, guest_id) = connect_ws(&ws_url).await;
    send_msg(
        &mut w_guest,
        SignalMessage::Join {
            room_id: RoomId::from("v04-room"),
            peer_name: "Guest".to_string(),
            metadata: None,
        },
    )
    .await;
    let _ = next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::WaitingInLobby { .. })
    })
    .await;

    send_msg(
        &mut w_host,
        SignalMessage::SendLobbyMessage {
            target_peer_id: Some(guest_id.clone()),
            text: "Sebentar ya, lagi mulai".to_string(),
        },
    )
    .await;
    match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::LobbyMessageReceived { .. })
    })
    .await
    {
        SignalMessage::LobbyMessageReceived { text, .. } => {
            assert_eq!(text, "Sebentar ya, lagi mulai");
        }
        other => panic!("Expected LobbyMessageReceived, got {other:?}"),
    }

    send_msg(
        &mut w_host,
        SignalMessage::ApproveWaitingPeer {
            target_peer_id: guest_id.clone(),
        },
    )
    .await;
    let _ = next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::RoomJoined { .. })
    })
    .await;

    send_msg(
        &mut w_guest,
        SignalMessage::DataMessage {
            destination_peer_ids: vec![],
            payload: "halo dari guest".to_string(),
            reliable: true,
        },
    )
    .await;
    match next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::DataReceived { .. })
    })
    .await
    {
        SignalMessage::DataReceived {
            source_peer_id,
            payload,
        } => {
            assert_eq!(source_peer_id, guest_id);
            assert_eq!(payload, "halo dari guest");
        }
        other => panic!("Expected DataReceived from approved guest, got {other:?}"),
    }

    send_msg(
        &mut w_host,
        SignalMessage::CreatePoll {
            question: "Lanjut demo?".to_string(),
            options: vec!["Gas".to_string(), "Istirahat".to_string()],
        },
    )
    .await;
    let poll_id = match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::PollCreated { .. })
    })
    .await
    {
        SignalMessage::PollCreated { poll } => {
            assert_eq!(poll.options.len(), 2);
            poll.id
        }
        other => panic!("Expected PollCreated, got {other:?}"),
    };

    send_msg(
        &mut w_guest,
        SignalMessage::VotePoll {
            poll_id: poll_id.clone(),
            option_index: 0,
        },
    )
    .await;
    match next_matching(&mut r_host, |m| {
        matches!(m, SignalMessage::PollUpdated { .. })
    })
    .await
    {
        SignalMessage::PollUpdated { poll } => {
            assert_eq!(poll.total_votes, 1);
            assert_eq!(poll.options[0].votes, 1);
        }
        other => panic!("Expected PollUpdated, got {other:?}"),
    }

    send_msg(
        &mut w_host,
        SignalMessage::SetSpotlight {
            peer_id: Some(host_id.clone()),
        },
    )
    .await;
    match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::SpotlightUpdated { .. })
    })
    .await
    {
        SignalMessage::SpotlightUpdated { peer_id, .. } => assert_eq!(peer_id, Some(host_id)),
        other => panic!("Expected SpotlightUpdated, got {other:?}"),
    }

    send_msg(
        &mut w_host,
        SignalMessage::PinMessage {
            text: "Meeting direkam".to_string(),
        },
    )
    .await;
    match next_matching(&mut r_guest, |m| {
        matches!(m, SignalMessage::PinnedMessageUpdated { .. })
    })
    .await
    {
        SignalMessage::PinnedMessageUpdated { message } => {
            assert_eq!(message.unwrap().text, "Meeting direkam");
        }
        other => panic!("Expected PinnedMessageUpdated, got {other:?}"),
    }
}
