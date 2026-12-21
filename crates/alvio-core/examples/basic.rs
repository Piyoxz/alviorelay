use alvio_core::{
    AlvioConfig, AlvioError, AudioCodec, IceServerConfig, PeerId, RoomId, SimulcastProfile,
    StreamKind, StreamLayer, TrackId, VideoCodec,
};
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Strongly typed, URL-safe validated identifiers
    let room = RoomId::try_new_url_safe("engineering-sync")?;
    let peer = PeerId::try_new("alice")?;
    let track = TrackId::try_new("camera-main")?;

    // Zero-allocation lookup by `&str` using `Borrow<str>`
    let mut active_rooms: HashMap<RoomId, Vec<(PeerId, TrackId)>> = HashMap::new();
    active_rooms.insert(room.clone(), vec![(peer.clone(), track.clone())]);
    println!(
        "Room '{room}' (url_safe={}) has {} tracked publisher(s)",
        room.is_url_safe(),
        active_rooms.get("engineering-sync").map_or(0, Vec::len)
    );

    // 2. Stream kinds, codecs & simulcast presets
    let kind: StreamKind = "screen_audio".parse()?;
    let layer = StreamLayer::for_bitrate(600_000, 300_000, 1_000_000);
    let presets = SimulcastProfile::standard_presets();
    println!(
        "Kind={kind} (is_screen={}), Audio={}, Video={}, Layer={layer} (rid={}), presets={}",
        kind.is_screen(),
        AudioCodec::default().mime_type(),
        VideoCodec::H264.mime_type(),
        layer.rid(),
        presets.len()
    );

    // 3. ICE server config with secret-redacting Debug & redacted() clone
    let turn = IceServerConfig::turn(
        "turns:turn.example.com:5349?transport=tcp",
        "alice",
        "s3cr3t-password",
    );
    turn.validate()?;
    println!("TURN config (redacted): {turn:?}");

    // 4. TOML configuration parsing, socket address helpers & redacted serialization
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
        "HTTP bind: {}, RTC UDP bind: {}, WHIP bind: {}",
        config.http_socket_addr()?,
        config.rtc_udp_socket_addr()?,
        config.ingress_whip_socket_addr()?
    );
    let safe_toml = config.redacted().to_toml_string()?;
    assert!(!safe_toml.contains("whip-token-value"));

    // 5. HTTP-ready structured error envelope
    let err = AlvioError::RoomFull(room);
    println!(
        "Error status={}, client_error={}, json={}",
        err.http_status_code(),
        err.is_client_error(),
        serde_json::to_string_pretty(&err.to_response())?
    );

    Ok(())
}
