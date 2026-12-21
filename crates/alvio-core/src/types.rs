//! Strongly typed domain identifiers, media enums, and ICE configuration types.

use crate::error::{AlvioError, AlvioResult};
use serde::{Deserialize, Serialize};
use std::borrow::{Borrow, Cow};
use std::fmt;
use std::net::Ipv6Addr;
use std::str::FromStr;

/// Maximum permitted length (in bytes) for validated domain identifiers.
pub const MAX_IDENTIFIER_LEN: usize = 128;

fn validate_identifier(kind: &str, value: &str) -> AlvioResult<()> {
    if value.trim().is_empty() {
        return Err(AlvioError::Validation(format!("{kind} cannot be empty")));
    }
    if value.len() > MAX_IDENTIFIER_LEN {
        return Err(AlvioError::Validation(format!(
            "{kind} exceeds maximum length of {MAX_IDENTIFIER_LEN} bytes"
        )));
    }
    if value.trim() != value {
        return Err(AlvioError::Validation(format!(
            "{kind} cannot have leading or trailing whitespace"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(AlvioError::Validation(format!(
            "{kind} cannot contain control characters"
        )));
    }
    Ok(())
}

/// Validates a `host` or `host:port` authority fragment (supporting bracketed IPv6 literals).
pub(crate) fn validate_host_port(hostport: &str) -> Result<(), &'static str> {
    if hostport.is_empty() {
        return Err("host cannot be empty");
    }

    if let Some(rest) = hostport.strip_prefix('[') {
        let Some((addr, after)) = rest.split_once(']') else {
            return Err("unclosed IPv6 bracket");
        };
        if addr.parse::<Ipv6Addr>().is_err() {
            return Err("invalid IPv6 address");
        }
        if !after.is_empty() {
            let Some(port_str) = after.strip_prefix(':') else {
                return Err("expected ':' before port after IPv6 address");
            };
            validate_nonzero_port(port_str)?;
        }
        return Ok(());
    }

    if hostport
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '[' | ']' | '@'))
    {
        return Err("host contains invalid characters");
    }

    let (host, port_opt) = match hostport.split_once(':') {
        Some((h, p)) => {
            if p.contains(':') {
                return Err("unexpected ':' in host (wrap IPv6 addresses in brackets)");
            }
            (h, Some(p))
        }
        None => (hostport, None),
    };

    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return Err("host is empty or has leading/trailing '.'");
    }
    if host.contains('/') {
        return Err("host cannot contain '/'");
    }

    if let Some(port_str) = port_opt {
        validate_nonzero_port(port_str)?;
    }

    Ok(())
}

fn validate_nonzero_port(port_str: &str) -> Result<(), &'static str> {
    let port: u16 = port_str.parse().map_err(|_| "invalid port number")?;
    if port == 0 {
        return Err("port cannot be 0");
    }
    Ok(())
}

macro_rules! define_id {
    ($name:ident, $doc:expr, $prefix:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Creates a new identifier without validation.
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            /// Creates a validated identifier, enforcing non-emptiness, length, whitespace,
            /// and control-character rules.
            pub fn try_new(id: impl Into<String>) -> AlvioResult<Self> {
                let value = id.into();
                validate_identifier(stringify!($name), &value)?;
                Ok(Self(value))
            }

            /// Validates this identifier instance using the same rules as [`Self::try_new`].
            ///
            /// Useful for checking values produced via [`Self::new`] or `Deserialize` at API
            /// boundaries.
            pub fn validate(&self) -> AlvioResult<()> {
                validate_identifier(stringify!($name), &self.0)
            }

            /// Returns `true` when the identifier is non-empty, within [`MAX_IDENTIFIER_LEN`],
            /// and contains only ASCII alphanumeric characters, `-`, or `_`.
            ///
            /// URL-safe identifiers avoid path traversal (`..`, `/`, `\`) and percent-encoding
            /// issues in endpoints such as `/whip/{room_id}` or recording file names.
            pub fn is_url_safe(&self) -> bool {
                !self.0.is_empty()
                    && self.0.len() <= MAX_IDENTIFIER_LEN
                    && self
                        .0
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            }

            /// Creates a validated identifier restricted to URL-safe ASCII characters
            /// (`A-Z`, `a-z`, `0-9`, `-`, `_`).
            pub fn try_new_url_safe(id: impl Into<String>) -> AlvioResult<Self> {
                let value = Self(id.into());
                if !value.is_url_safe() {
                    return Err(AlvioError::Validation(format!(
                        "{} must be 1..={MAX_IDENTIFIER_LEN} ASCII alphanumeric, '-', or '_' characters",
                        stringify!($name)
                    )));
                }
                Ok(value)
            }

            /// Generates a random identifier prefixed with a type-specific tag.
            #[cfg(feature = "uuid")]
            #[cfg_attr(docsrs, doc(cfg(feature = "uuid")))]
            pub fn generate() -> Self {
                Self(format!("{}_{}", $prefix, uuid::Uuid::new_v4().simple()))
            }

            /// Borrows the underlying identifier string.
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consumes the wrapper and returns the inner `String`.
            pub fn into_inner(self) -> String {
                self.0
            }

            /// Returns the byte length of the identifier.
            pub fn len(&self) -> usize {
                self.0.len()
            }

            /// Returns `true` if the identifier string is empty.
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self(s.to_string())
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                Self(s)
            }
        }

        impl From<Box<str>> for $name {
            fn from(s: Box<str>) -> Self {
                Self(s.into_string())
            }
        }

        impl From<Cow<'_, str>> for $name {
            fn from(s: Cow<'_, str>) -> Self {
                Self(s.into_owned())
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl FromStr for $name {
            type Err = AlvioError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::try_new(s)
            }
        }

        impl PartialEq<str> for $name {
            fn eq(&self, other: &str) -> bool {
                self.0 == other
            }
        }

        impl PartialEq<&str> for $name {
            fn eq(&self, other: &&str) -> bool {
                self.0 == *other
            }
        }

        impl PartialEq<String> for $name {
            fn eq(&self, other: &String) -> bool {
                self.0 == *other
            }
        }

        impl PartialEq<$name> for &str {
            fn eq(&self, other: &$name) -> bool {
                *self == other.0
            }
        }

        impl PartialEq<$name> for String {
            fn eq(&self, other: &$name) -> bool {
                *self == other.0
            }
        }
    };
}

define_id!(RoomId, "Unique identifier for an AlvioRelay room.", "room");
define_id!(
    PeerId,
    "Unique identifier for an active peer in a room.",
    "peer"
);
define_id!(
    TrackId,
    "Unique identifier for a published media track.",
    "trk"
);
define_id!(
    SessionId,
    "Unique identifier for a signaling or media session.",
    "sess"
);
define_id!(
    NodeId,
    "Unique identifier for a relay node in a cluster.",
    "node"
);

/// Media stream kind published by a peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    /// Microphone or primary audio stream.
    Audio,
    /// Camera or primary video stream.
    Video,
    /// Screen-share video stream.
    Screen,
    /// Screen-share system audio stream.
    #[serde(alias = "screenaudio")]
    ScreenAudio,
}

impl StreamKind {
    /// Returns the canonical `snake_case` representation of this stream kind.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Screen => "screen",
            Self::ScreenAudio => "screen_audio",
        }
    }

    /// Returns `true` for audio streams (`Audio` or `ScreenAudio`).
    pub const fn is_audio(&self) -> bool {
        matches!(self, Self::Audio | Self::ScreenAudio)
    }

    /// Returns `true` for video streams (`Video` or `Screen`).
    pub const fn is_video(&self) -> bool {
        matches!(self, Self::Video | Self::Screen)
    }

    /// Returns `true` for screen-capture streams (`Screen` or `ScreenAudio`).
    pub const fn is_screen(&self) -> bool {
        matches!(self, Self::Screen | Self::ScreenAudio)
    }
}

impl fmt::Display for StreamKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StreamKind {
    type Err = AlvioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "audio" => Ok(Self::Audio),
            "video" => Ok(Self::Video),
            "screen" => Ok(Self::Screen),
            "screen_audio" | "screenaudio" => Ok(Self::ScreenAudio),
            other => Err(AlvioError::Validation(format!(
                "Unknown stream kind: '{other}'"
            ))),
        }
    }
}

/// Quality layer for simulcast streams.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum StreamLayer {
    /// Lowest quality simulcast layer (RID `"q"`).
    Low,
    /// Medium quality simulcast layer (RID `"h"`).
    Medium,
    /// Highest quality simulcast layer (RID `"f"`).
    #[default]
    High,
}

impl StreamLayer {
    /// All simulcast layers ordered from lowest to highest quality.
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    /// Returns the canonical lowercase name of this layer.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    /// Returns the standard WebRTC simulcast RID (`"q"`, `"h"`, or `"f"`).
    pub const fn rid(&self) -> &'static str {
        match self {
            Self::Low => "q",
            Self::Medium => "h",
            Self::High => "f",
        }
    }

    /// Parses a simulcast layer from a WebRTC RID or layer name (case-insensitive).
    pub fn from_rid(rid: &str) -> Option<Self> {
        match rid.trim().to_ascii_lowercase().as_str() {
            "q" | "low" => Some(Self::Low),
            "h" | "medium" | "med" => Some(Self::Medium),
            "f" | "high" => Some(Self::High),
            _ => None,
        }
    }

    /// Steps down one quality tier, returning `None` if already at [`Self::Low`].
    pub const fn step_down(&self) -> Option<Self> {
        match self {
            Self::Low => None,
            Self::Medium => Some(Self::Low),
            Self::High => Some(Self::Medium),
        }
    }

    /// Steps up one quality tier, returning `None` if already at [`Self::High`].
    pub const fn step_up(&self) -> Option<Self> {
        match self {
            Self::Low => Some(Self::Medium),
            Self::Medium => Some(Self::High),
            Self::High => None,
        }
    }

    /// Selects the highest appropriate layer for an available bitrate estimate.
    ///
    /// - Below `low_max_bps`: [`Self::Low`]
    /// - Below `mid_max_bps`: [`Self::Medium`]
    /// - At or above `mid_max_bps`: [`Self::High`]
    pub const fn for_bitrate(bitrate_bps: u64, low_max_bps: u64, mid_max_bps: u64) -> Self {
        if bitrate_bps < low_max_bps {
            Self::Low
        } else if bitrate_bps < mid_max_bps {
            Self::Medium
        } else {
            Self::High
        }
    }
}

/// Supported WebRTC audio codecs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioCodec {
    /// Opus wideband interactive audio codec (48 kHz stereo).
    #[default]
    Opus,
    /// G.711 μ-law telephony codec (8 kHz mono).
    Pcmu,
    /// G.711 A-law telephony codec (8 kHz mono).
    Pcma,
}

impl AudioCodec {
    /// Returns the canonical lowercase codec name.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Opus => "opus",
            Self::Pcmu => "pcmu",
            Self::Pcma => "pcma",
        }
    }

    /// Returns the standard SDP/RTP MIME type for this audio codec.
    pub const fn mime_type(&self) -> &'static str {
        match self {
            Self::Opus => "audio/opus",
            Self::Pcmu => "audio/PCMU",
            Self::Pcma => "audio/PCMA",
        }
    }

    /// Returns the default RTP clock rate in Hz.
    pub const fn default_clock_rate(&self) -> u32 {
        match self {
            Self::Opus => 48_000,
            Self::Pcmu | Self::Pcma => 8_000,
        }
    }

    /// Returns the default number of audio channels.
    pub const fn default_channels(&self) -> u8 {
        match self {
            Self::Opus => 2,
            Self::Pcmu | Self::Pcma => 1,
        }
    }
}

impl fmt::Display for AudioCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AudioCodec {
    type Err = AlvioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "opus" => Ok(Self::Opus),
            "pcmu" => Ok(Self::Pcmu),
            "pcma" => Ok(Self::Pcma),
            other => Err(AlvioError::Validation(format!(
                "Unknown audio codec: '{other}'"
            ))),
        }
    }
}

/// Supported WebRTC video codecs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    /// VP8 video codec (90 kHz).
    #[default]
    Vp8,
    /// VP9 video codec (90 kHz).
    Vp9,
    /// H.264 / AVC video codec (90 kHz).
    H264,
    /// AV1 video codec (90 kHz).
    Av1,
}

impl VideoCodec {
    /// Returns the canonical lowercase codec name.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Vp8 => "vp8",
            Self::Vp9 => "vp9",
            Self::H264 => "h264",
            Self::Av1 => "av1",
        }
    }

    /// Returns the standard SDP/RTP MIME type for this video codec.
    pub const fn mime_type(&self) -> &'static str {
        match self {
            Self::Vp8 => "video/VP8",
            Self::Vp9 => "video/VP9",
            Self::H264 => "video/H264",
            Self::Av1 => "video/AV1",
        }
    }

    /// Returns the standard RTP video clock rate in Hz (`90_000`).
    pub const fn default_clock_rate(&self) -> u32 {
        90_000
    }
}

impl fmt::Display for VideoCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for VideoCodec {
    type Err = AlvioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vp8" => Ok(Self::Vp8),
            "vp9" => Ok(Self::Vp9),
            "h264" => Ok(Self::H264),
            "av1" => Ok(Self::Av1),
            other => Err(AlvioError::Validation(format!(
                "Unknown video codec: '{other}'"
            ))),
        }
    }
}

/// Encoding profile for a single WebRTC simulcast layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SimulcastProfile {
    /// Simulcast quality tier.
    pub layer: StreamLayer,
    /// Target maximum bitrate for this layer in bits per second.
    pub max_bitrate_bps: u64,
    /// Spatial resolution downscale factor (for example `4`, `2`, or `1`).
    pub scale_resolution_down_by: u8,
}

impl SimulcastProfile {
    /// Constructs a new simulcast encoding profile.
    pub const fn new(
        layer: StreamLayer,
        max_bitrate_bps: u64,
        scale_resolution_down_by: u8,
    ) -> Self {
        Self {
            layer,
            max_bitrate_bps,
            scale_resolution_down_by,
        }
    }

    /// Returns the standard WebRTC RID corresponding to this profile's layer.
    pub const fn rid(&self) -> &'static str {
        self.layer.rid()
    }

    /// Returns the standard three-tier simulcast presets (`Low`, `Medium`, `High`).
    pub const fn standard_presets() -> [Self; 3] {
        [
            Self::new(StreamLayer::Low, 150_000, 4),
            Self::new(StreamLayer::Medium, 500_000, 2),
            Self::new(StreamLayer::High, 1_500_000, 1),
        ]
    }
}

impl fmt::Display for StreamLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StreamLayer {
    type Err = AlvioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_rid(s)
            .ok_or_else(|| AlvioError::Validation(format!("Unknown stream layer: '{s}'")))
    }
}

/// WebRTC peer connection state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionState {
    /// Initial handshake in progress.
    Connecting,
    /// Peer connection is active and exchanging media/data.
    Connected,
    /// Attempting to recover a lost connection.
    Reconnecting,
    /// Peer connection is closed or not yet established.
    #[default]
    Disconnected,
    /// Connection failed unrecoverably.
    Failed,
}

impl ConnectionState {
    /// Returns the canonical lowercase name of this connection state.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Reconnecting => "reconnecting",
            Self::Disconnected => "disconnected",
            Self::Failed => "failed",
        }
    }

    /// Returns `true` when the state is [`Self::Connected`].
    pub const fn is_connected(&self) -> bool {
        matches!(self, Self::Connected)
    }

    /// Returns `true` when the state is terminal ([`Self::Disconnected`] or [`Self::Failed`]).
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Disconnected | Self::Failed)
    }
}

impl fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ConnectionState {
    type Err = AlvioError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "connecting" => Ok(Self::Connecting),
            "connected" => Ok(Self::Connected),
            "reconnecting" => Ok(Self::Reconnecting),
            "disconnected" => Ok(Self::Disconnected),
            "failed" => Ok(Self::Failed),
            other => Err(AlvioError::Validation(format!(
                "Unknown connection state: '{other}'"
            ))),
        }
    }
}

/// Configuration for an ICE/STUN/TURN server.
///
/// The [`fmt::Debug`] implementation redacts `credential` to avoid leaking secrets in logs.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IceServerConfig {
    /// One or more STUN/TURN URLs (for example, `stun:stun.l.google.com:19302`).
    pub urls: Vec<String>,
    /// Optional TURN username.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Optional TURN credential/password (redacted in `Debug` output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
}

impl fmt::Debug for IceServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IceServerConfig")
            .field("urls", &self.urls)
            .field("username", &self.username)
            .field(
                "credential",
                &self.credential.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl IceServerConfig {
    /// Constructs a STUN server configuration with a single URL.
    pub fn stun(url: impl Into<String>) -> Self {
        Self {
            urls: vec![url.into()],
            username: None,
            credential: None,
        }
    }

    /// Constructs a TURN server configuration with credentials.
    pub fn turn(
        url: impl Into<String>,
        username: impl Into<String>,
        credential: impl Into<String>,
    ) -> Self {
        Self {
            urls: vec![url.into()],
            username: Some(username.into()),
            credential: Some(credential.into()),
        }
    }

    /// Returns the default public Google STUN server configuration.
    pub fn google_stun() -> Self {
        Self::stun("stun:stun.l.google.com:19302")
    }

    /// Appends an additional STUN/TURN URL to this server entry.
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.urls.push(url.into());
        self
    }

    /// Returns a clone with `credential` replaced by `"[REDACTED]"` if present.
    pub fn redacted(&self) -> Self {
        Self {
            urls: self.urls.clone(),
            username: self.username.clone(),
            credential: self.credential.as_ref().map(|_| "[REDACTED]".to_string()),
        }
    }

    /// Returns `true` if any configured URL uses the `turn:` or `turns:` scheme.
    pub fn is_turn(&self) -> bool {
        self.urls.iter().any(|url| {
            let lower = url.trim().to_ascii_lowercase();
            lower.starts_with("turn:") || lower.starts_with("turns:")
        })
    }

    /// Validates URLs, ICE schemes, host/port syntax, and credential completeness.
    pub fn validate(&self) -> AlvioResult<()> {
        if self.urls.is_empty() {
            return Err(AlvioError::Config(
                "ICE server must contain at least one URL".to_string(),
            ));
        }

        for url in &self.urls {
            if url.chars().any(char::is_control) {
                return Err(AlvioError::Config(format!(
                    "Invalid ICE server URL '{url}': cannot contain control characters"
                )));
            }
            let trimmed = url.trim();
            if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
                return Err(AlvioError::Config(format!(
                    "Invalid ICE server URL '{url}': must not be empty or contain whitespace"
                )));
            }

            let lower = trimmed.to_ascii_lowercase();
            let remainder = if let Some(rest) = lower.strip_prefix("stuns:") {
                Some(rest)
            } else if let Some(rest) = lower.strip_prefix("stun:") {
                Some(rest)
            } else if let Some(rest) = lower.strip_prefix("turns:") {
                Some(rest)
            } else {
                lower.strip_prefix("turn:")
            };

            let Some(after_scheme) = remainder else {
                return Err(AlvioError::Config(format!(
                    "Invalid ICE server URL '{url}': expected stun:, stuns:, turn:, or turns:"
                )));
            };

            let hostport = after_scheme
                .split_once('?')
                .map_or(after_scheme, |(hp, _)| hp);
            validate_host_port(hostport).map_err(|reason| {
                AlvioError::Config(format!("Invalid ICE server URL '{url}': {reason}"))
            })?;
        }

        if self
            .username
            .as_deref()
            .is_some_and(|u| u.trim().is_empty())
        {
            return Err(AlvioError::Config(
                "ICE server username cannot be empty or whitespace".to_string(),
            ));
        }
        if self
            .credential
            .as_deref()
            .is_some_and(|c| c.trim().is_empty())
        {
            return Err(AlvioError::Config(
                "ICE server credential cannot be empty or whitespace".to_string(),
            ));
        }
        if self.username.is_some() != self.credential.is_some() {
            return Err(AlvioError::Config(
                "ICE server username and credential must both be set together".to_string(),
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_identifier_types_and_borrow_lookup() {
        let room = RoomId::from("room-alpha");
        assert_eq!(room.as_str(), "room-alpha");
        assert_eq!(format!("{room}"), "room-alpha");
        assert_eq!(room, "room-alpha");
        assert_eq!("room-alpha", room);
        assert_eq!(room, "room-alpha".to_string());
        assert_eq!("room-alpha".to_string(), room);
        assert_eq!(room.len(), 10);
        assert!(!room.is_empty());

        let mut rooms = HashMap::new();
        rooms.insert(room.clone(), 42usize);
        assert_eq!(rooms.get("room-alpha"), Some(&42));

        let peer = PeerId::from(Cow::Borrowed("peer-42"));
        assert_eq!(peer.as_str(), "peer-42");

        let track = TrackId::from(Box::<str>::from("track-camera-01"));
        assert_eq!(track.into_inner(), "track-camera-01");

        let session = SessionId::new("sess-1");
        let node = NodeId::new("node-1");
        let raw_node: String = node.into();
        assert_eq!(session.as_ref(), "sess-1");
        assert_eq!(raw_node, "node-1");
    }

    #[test]
    fn test_identifier_validation() {
        assert!(RoomId::try_new("valid-room_01").is_ok());
        assert!(RoomId::new("valid-room_01").validate().is_ok());
        assert!(RoomId::new("bad\nroom").validate().is_err());
        assert!("room-99".parse::<RoomId>().is_ok());
        assert!(RoomId::try_new("").is_err());
        assert!(RoomId::try_new("   ").is_err());
        assert!(RoomId::try_new(" leading").is_err());
        assert!(RoomId::try_new("trailing ").is_err());
        assert!(RoomId::try_new("bad\nroom").is_err());

        assert!(RoomId::try_new_url_safe("room-01_a").is_ok());
        assert!(RoomId::new("room-01_a").is_url_safe());
        assert!(RoomId::try_new_url_safe("../etc").is_err());
        assert!(RoomId::try_new_url_safe("a/b").is_err());
        assert!(RoomId::try_new_url_safe("has space").is_err());
        assert!(RoomId::try_new_url_safe("").is_err());
        assert!(!RoomId::new("a\\b").is_url_safe());

        let too_long = "a".repeat(MAX_IDENTIFIER_LEN + 1);
        assert!(PeerId::try_new(too_long.clone()).is_err());
        assert!(PeerId::try_new_url_safe(too_long).is_err());
        let exact_max = "a".repeat(MAX_IDENTIFIER_LEN);
        assert!(PeerId::try_new(exact_max).is_ok());
    }

    #[test]
    fn test_identifier_serde_transparent() {
        let id = RoomId::new("eng-sync");
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"eng-sync\"");
        let parsed: RoomId = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, id);
    }

    #[test]
    fn test_stream_kind_serde_and_helpers() {
        assert_eq!(StreamKind::Video.to_string(), "video");
        assert_eq!(StreamKind::ScreenAudio.to_string(), "screen_audio");

        let json = serde_json::to_string(&StreamKind::ScreenAudio).unwrap();
        assert_eq!(json, "\"screen_audio\"");
        assert_eq!(
            serde_json::from_str::<StreamKind>("\"screen_audio\"").unwrap(),
            StreamKind::ScreenAudio
        );
        assert_eq!(
            serde_json::from_str::<StreamKind>("\"screenaudio\"").unwrap(),
            StreamKind::ScreenAudio
        );

        assert_eq!(
            "SCREEN_AUDIO".parse::<StreamKind>().unwrap(),
            StreamKind::ScreenAudio
        );
        assert_eq!(
            "screenaudio".parse::<StreamKind>().unwrap(),
            StreamKind::ScreenAudio
        );
        assert!("invalid".parse::<StreamKind>().is_err());

        assert!(StreamKind::Audio.is_audio());
        assert!(StreamKind::ScreenAudio.is_audio());
        assert!(StreamKind::Video.is_video());
        assert!(StreamKind::Screen.is_video());
        assert!(StreamKind::Screen.is_screen());
        assert!(StreamKind::ScreenAudio.is_screen());
        assert!(!StreamKind::Audio.is_video());
    }

    #[test]
    fn test_stream_layer_rid_and_stepping() {
        assert_eq!(StreamLayer::default(), StreamLayer::High);
        assert_eq!(
            StreamLayer::ALL,
            [StreamLayer::Low, StreamLayer::Medium, StreamLayer::High]
        );
        assert!(StreamLayer::High > StreamLayer::Medium);
        assert!(StreamLayer::Medium > StreamLayer::Low);

        assert_eq!(StreamLayer::Low.rid(), "q");
        assert_eq!(StreamLayer::Medium.rid(), "h");
        assert_eq!(StreamLayer::High.rid(), "f");

        assert_eq!(StreamLayer::from_rid("Q"), Some(StreamLayer::Low));
        assert_eq!(StreamLayer::from_rid("med"), Some(StreamLayer::Medium));
        assert_eq!(StreamLayer::from_rid("high"), Some(StreamLayer::High));
        assert_eq!(StreamLayer::from_rid("ultra"), None);
        assert!("ultra".parse::<StreamLayer>().is_err());

        assert_eq!(StreamLayer::High.step_down(), Some(StreamLayer::Medium));
        assert_eq!(StreamLayer::Medium.step_down(), Some(StreamLayer::Low));
        assert_eq!(StreamLayer::Low.step_down(), None);
        assert_eq!(StreamLayer::Low.step_up(), Some(StreamLayer::Medium));
        assert_eq!(StreamLayer::Medium.step_up(), Some(StreamLayer::High));
        assert_eq!(StreamLayer::High.step_up(), None);

        assert_eq!(
            StreamLayer::for_bitrate(150_000, 300_000, 1_000_000),
            StreamLayer::Low
        );
        assert_eq!(
            StreamLayer::for_bitrate(500_000, 300_000, 1_000_000),
            StreamLayer::Medium
        );
        assert_eq!(
            StreamLayer::for_bitrate(1_000_000, 300_000, 1_000_000),
            StreamLayer::High
        );
    }

    #[test]
    fn test_codecs_and_simulcast_profiles() {
        assert_eq!(AudioCodec::default(), AudioCodec::Opus);
        assert_eq!(AudioCodec::Opus.mime_type(), "audio/opus");
        assert_eq!(AudioCodec::Opus.default_clock_rate(), 48_000);
        assert_eq!(AudioCodec::Opus.default_channels(), 2);
        assert_eq!(AudioCodec::Pcmu.mime_type(), "audio/PCMU");
        assert_eq!(AudioCodec::Pcma.default_clock_rate(), 8_000);
        assert_eq!(AudioCodec::Pcmu.default_channels(), 1);
        assert_eq!("PCMA".parse::<AudioCodec>().unwrap(), AudioCodec::Pcma);
        assert_eq!(AudioCodec::Pcmu.to_string(), "pcmu");
        assert_eq!(
            serde_json::to_string(&AudioCodec::Opus).unwrap(),
            "\"opus\""
        );
        assert!("aac".parse::<AudioCodec>().is_err());

        assert_eq!(VideoCodec::default(), VideoCodec::Vp8);
        assert_eq!(VideoCodec::Vp8.mime_type(), "video/VP8");
        assert_eq!(VideoCodec::Vp9.mime_type(), "video/VP9");
        assert_eq!(VideoCodec::H264.mime_type(), "video/H264");
        assert_eq!(VideoCodec::Av1.mime_type(), "video/AV1");
        assert_eq!(VideoCodec::H264.default_clock_rate(), 90_000);
        assert_eq!("AV1".parse::<VideoCodec>().unwrap(), VideoCodec::Av1);
        assert_eq!(VideoCodec::Vp9.to_string(), "vp9");
        assert_eq!(
            serde_json::from_str::<VideoCodec>("\"h264\"").unwrap(),
            VideoCodec::H264
        );
        assert!("hevc".parse::<VideoCodec>().is_err());

        let presets = SimulcastProfile::standard_presets();
        assert_eq!(
            presets[0],
            SimulcastProfile::new(StreamLayer::Low, 150_000, 4)
        );
        assert_eq!(presets[0].rid(), "q");
        assert_eq!(
            presets[1],
            SimulcastProfile::new(StreamLayer::Medium, 500_000, 2)
        );
        assert_eq!(presets[1].rid(), "h");
        assert_eq!(
            presets[2],
            SimulcastProfile::new(StreamLayer::High, 1_500_000, 1)
        );
        assert_eq!(presets[2].rid(), "f");
        let json = serde_json::to_string(&presets[1]).unwrap();
        let parsed: SimulcastProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, presets[1]);
    }

    #[test]
    fn test_connection_state_helpers() {
        assert_eq!(ConnectionState::default(), ConnectionState::Disconnected);
        assert!(ConnectionState::Connected.is_connected());
        assert!(!ConnectionState::Connecting.is_connected());
        assert!(ConnectionState::Disconnected.is_terminal());
        assert!(ConnectionState::Failed.is_terminal());
        assert!(!ConnectionState::Reconnecting.is_terminal());
        assert_eq!(
            "Reconnecting".parse::<ConnectionState>().unwrap(),
            ConnectionState::Reconnecting
        );
        assert_eq!(ConnectionState::Failed.to_string(), "failed");
        assert!("unknown".parse::<ConnectionState>().is_err());
    }

    #[test]
    fn test_ice_server_config_redaction_and_validation() {
        let stun = IceServerConfig::google_stun();
        assert!(!stun.is_turn());
        assert!(stun.validate().is_ok());

        let multi = stun
            .clone()
            .with_url("  turns:turn.example.com:5349?transport=tcp");
        assert!(multi.is_turn());
        assert!(multi.validate().is_ok());

        let ipv6 = IceServerConfig::stun("stun:[2001:db8::1]:3478");
        assert!(ipv6.validate().is_ok());

        let turn = IceServerConfig::turn(
            "turns:turn.example.com:5349?transport=tcp",
            "alice",
            "super-secret",
        );
        assert!(turn.is_turn());
        assert!(turn.validate().is_ok());

        let debug_str = format!("{turn:?}");
        assert!(!debug_str.contains("super-secret"));
        assert!(debug_str.contains("[REDACTED]"));

        let redacted = turn.redacted();
        assert_eq!(redacted.credential.as_deref(), Some("[REDACTED]"));
        assert_eq!(redacted.username.as_deref(), Some("alice"));

        assert!(IceServerConfig {
            urls: vec![],
            username: None,
            credential: None,
        }
        .validate()
        .is_err());
        assert!(IceServerConfig::stun("http://example.com")
            .validate()
            .is_err());
        assert!(IceServerConfig::stun("stun:").validate().is_err());
        assert!(IceServerConfig::stun("stun:host with space")
            .validate()
            .is_err());
        assert!(IceServerConfig::stun("stun:example.com\r\n")
            .validate()
            .is_err());
        assert!(IceServerConfig::stun("stun:example.com:0")
            .validate()
            .is_err());
        assert!(IceServerConfig::stun("stun:example.com:99999")
            .validate()
            .is_err());
        assert!(IceServerConfig::stun("stun:[2001:db8::1")
            .validate()
            .is_err());
        assert!(IceServerConfig {
            urls: vec!["turn:turn.example.com:3478".into()],
            username: Some("alice".into()),
            credential: None,
        }
        .validate()
        .is_err());
        assert!(IceServerConfig {
            urls: vec!["turn:turn.example.com:3478".into()],
            username: Some("alice".into()),
            credential: Some("   ".into()),
        }
        .validate()
        .is_err());
    }

    #[cfg(feature = "uuid")]
    #[test]
    fn test_identifier_uuid_generation() {
        let room = RoomId::generate();
        let peer = PeerId::generate();
        let track = TrackId::generate();
        let session = SessionId::generate();
        let node = NodeId::generate();

        assert!(room.as_str().starts_with("room_"));
        assert!(peer.as_str().starts_with("peer_"));
        assert!(track.as_str().starts_with("trk_"));
        assert!(session.as_str().starts_with("sess_"));
        assert!(node.as_str().starts_with("node_"));
    }
}
