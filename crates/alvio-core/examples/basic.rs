use alvio_core::{
    AlvioConfig, AlvioError, IceServerConfig, PeerId, RoomId, StreamKind, StreamLayer, TrackId,
};
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Strongly typed, validated identifiers
    let room = RoomId::try_new("engineering-sync")?;
    let peer = PeerId::try_new("alice")?;
    let track = TrackId::try_new("camera-main")?;

    // Zero-allocation lookup by `&str` using `Borrow<str>`
    let mut active_rooms: HashMap<RoomId, Vec<(PeerId, TrackId)>> = HashMap::new();
    active_rooms.insert(room.clone(), vec![(peer.clone(), track.clone())]);
    println!(
        "Room '{room}' has {} tracked publisher(s)",
        active_rooms.get("engineering-sync").map_or(0, Vec::len)
    );

    // 2. Simulcast layer switching & stream kinds
    let kind: StreamKind = "screen_audio".parse()?;
    let layer = StreamLayer::High;
    println!(
        "Kind={kind} (is_screen={}), Layer={layer} (rid={}), step_down={:?}",
        kind.is_screen(),
        layer.rid(),
        layer.step_down()
    );

    // 3. ICE server config with secret-redacting Debug
    let turn = IceServerConfig::turn("turns:turn.example.com:5349", "alice", "s3cr3t-password");
    turn.validate()?;
    println!("TURN config (redacted): {turn:?}");

    // 4. TOML configuration parsing & socket address helpers
    let config = AlvioConfig::load_from_str(
        r#"
[server]
node_id = "edge-id-1"
http_port = 7880

[rtc]
udp_port = 7882

[ingress]
enabled = true
whip_port = 7885
bearer_token = "whip-token-value"
"#,
    )?;
    println!(
        "HTTP bind: {}, RTC UDP bind: {}, config={config:?}",
        config.http_socket_addr()?,
        config.rtc_udp_socket_addr()?
    );

    // 5. HTTP-ready structured error envelope
    let err = AlvioError::RoomFull(room);
    println!(
        "Error status={}, retryable={}, json={}",
        err.http_status_code(),
        err.is_retryable(),
        serde_json::to_string_pretty(&err.to_response())?
    );

    Ok(())
}
