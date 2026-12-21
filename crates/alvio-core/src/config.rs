//! Configuration structures, TOML loader, environment overrides, and validation.
//!
//! # Example
//!
//! ```
//! use alvio_core::AlvioConfig;
//!
//! let config = AlvioConfig::load_from_str(r#"
//! [server]
//! node_id = "edge-sg-1"
//! http_port = 8080
//!
//! [rtc]
//! udp_port = 9000
//! "#)?;
//!
//! assert_eq!(config.server.node_id, "edge-sg-1");
//! assert_eq!(config.http_socket_addr()?.to_string(), "0.0.0.0:8080");
//! # Ok::<(), alvio_core::AlvioError>(())
//! ```

use crate::error::{AlvioError, AlvioResult};
use crate::types::IceServerConfig;
use serde::{Deserialize, Serialize};
use std::env;
use std::fmt;
use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;

/// Root configuration for an AlvioRelay node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AlvioConfig {
    /// Control-plane HTTP/WebSocket server settings.
    #[serde(default)]
    pub server: ServerConfig,
    /// WebRTC media transport settings.
    #[serde(default)]
    pub rtc: RtcConfig,
    /// Default room behavior and limits.
    #[serde(default)]
    pub room: RoomConfig,
    /// Authentication settings.
    #[serde(default)]
    pub auth: AuthConfig,
    /// Recording/egress settings.
    #[serde(default)]
    pub egress: EgressConfig,
    /// WHIP ingress settings.
    #[serde(default)]
    pub ingress: IngressConfig,
    /// Asynchronous webhook delivery settings.
    #[serde(default)]
    pub webhooks: WebhooksConfig,
}

/// HTTP/WebSocket server configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    /// Unique node identifier.
    #[serde(default = "default_node_id")]
    pub node_id: String,
    /// IP address to bind the HTTP/WebSocket and RTC listeners to.
    #[serde(default = "default_bind_address")]
    pub bind_address: String,
    /// TCP port for HTTP endpoints (health, metrics, WHIP, WebSocket upgrade).
    #[serde(default = "default_http_port")]
    pub http_port: u16,
    /// TCP port for WebSocket signaling.
    #[serde(default = "default_ws_port")]
    pub ws_port: u16,
    /// Default log filter level (for example, `"info"` or `"debug"`).
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            node_id: default_node_id(),
            bind_address: default_bind_address(),
            http_port: default_http_port(),
            ws_port: default_ws_port(),
            log_level: default_log_level(),
        }
    }
}

fn default_node_id() -> String {
    "alvio-node-01".to_string()
}
fn default_bind_address() -> String {
    "0.0.0.0".to_string()
}
fn default_http_port() -> u16 {
    7880
}
fn default_ws_port() -> u16 {
    7880
}
fn default_log_level() -> String {
    "info".to_string()
}

/// WebRTC media transport configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtcConfig {
    /// UDP port for RTP/RTCP media packets.
    #[serde(default = "default_udp_port")]
    pub udp_port: u16,
    /// TCP fallback port for WebRTC media.
    #[serde(default = "default_tcp_port")]
    pub tcp_port: u16,
    /// Whether to advertise `external_ip` in ICE candidates.
    #[serde(default)]
    pub use_external_ip: bool,
    /// Optional public IP address advertised to remote peers.
    pub external_ip: Option<String>,
    /// ICE/STUN/TURN servers provided to connecting peers.
    #[serde(default = "default_ice_servers")]
    pub ice_servers: Vec<IceServerConfig>,
}

impl Default for RtcConfig {
    fn default() -> Self {
        Self {
            udp_port: default_udp_port(),
            tcp_port: default_tcp_port(),
            use_external_ip: false,
            external_ip: None,
            ice_servers: default_ice_servers(),
        }
    }
}

fn default_udp_port() -> u16 {
    7882
}
fn default_tcp_port() -> u16 {
    7881
}
fn default_ice_servers() -> Vec<IceServerConfig> {
    vec![IceServerConfig::google_stun()]
}

/// Room lifecycle and capacity defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomConfig {
    /// Seconds to wait before purging an empty room.
    #[serde(default = "default_empty_timeout")]
    pub empty_timeout_secs: u64,
    /// Maximum number of concurrent peers allowed in a single room.
    #[serde(default = "default_max_peers")]
    pub max_peers_per_room: usize,
    /// Whether WebRTC SCTP data channels are enabled by default.
    #[serde(default = "default_true")]
    pub enable_data_channels: bool,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            empty_timeout_secs: default_empty_timeout(),
            max_peers_per_room: default_max_peers(),
            enable_data_channels: default_true(),
        }
    }
}

fn default_empty_timeout() -> u64 {
    300
}
fn default_max_peers() -> usize {
    100
}
fn default_true() -> bool {
    true
}

/// Authentication provider configuration.
///
/// The [`fmt::Debug`] implementation redacts `secret_key` to avoid leaking secrets in logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthConfig {
    /// Provider name: `"no_auth"`, `"jwt"`, or `"api_key"`.
    #[serde(default = "default_auth_provider")]
    pub provider: String,
    /// Shared secret or signing key (redacted in `Debug` output).
    pub secret_key: Option<String>,
}

impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthConfig")
            .field("provider", &self.provider)
            .field(
                "secret_key",
                &self.secret_key.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            provider: default_auth_provider(),
            secret_key: None,
        }
    }
}

fn default_auth_provider() -> String {
    "no_auth".to_string()
}

/// Recording / egress configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressConfig {
    /// Enables egress recording pipelines.
    #[serde(default)]
    pub enabled: bool,
    /// Storage backend name: `"local"` or `"s3"`.
    #[serde(default = "default_storage_backend")]
    pub storage_backend: String,
    /// Directory path used when `storage_backend` is `"local"`.
    #[serde(default = "default_storage_dir")]
    pub local_storage_dir: String,
}

impl Default for EgressConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            storage_backend: default_storage_backend(),
            local_storage_dir: default_storage_dir(),
        }
    }
}

fn default_storage_backend() -> String {
    "local".to_string()
}
fn default_storage_dir() -> String {
    "./recordings".to_string()
}

/// WHIP ingress endpoint configuration.
///
/// The [`fmt::Debug`] implementation redacts `bearer_token` to avoid leaking secrets in logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngressConfig {
    /// Enables standalone WHIP ingress.
    #[serde(default)]
    pub enabled: bool,
    /// Port dedicated to WHIP ingestion traffic.
    #[serde(default = "default_whip_port")]
    pub whip_port: u16,
    /// Optional bearer token required for WHIP publishing (redacted in `Debug` output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token: Option<String>,
}

impl fmt::Debug for IngressConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IngressConfig")
            .field("enabled", &self.enabled)
            .field("whip_port", &self.whip_port)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl Default for IngressConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            whip_port: default_whip_port(),
            bearer_token: None,
        }
    }
}

fn default_whip_port() -> u16 {
    7885
}

/// Asynchronous webhook dispatcher configuration.
///
/// The [`fmt::Debug`] implementation redacts `secret` to avoid leaking secrets in logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WebhooksConfig {
    /// Enables webhook delivery.
    #[serde(default)]
    pub enabled: bool,
    /// Target HTTP/HTTPS endpoint URL (also accepts the TOML/JSON alias `"url"`).
    #[serde(default, alias = "url", skip_serializing_if = "Option::is_none")]
    pub endpoint_url: Option<String>,
    /// Optional HMAC-SHA256 signing secret (redacted in `Debug` output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

impl fmt::Debug for WebhooksConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhooksConfig")
            .field("enabled", &self.enabled)
            .field("endpoint_url", &self.endpoint_url)
            .field("secret", &self.secret.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

impl WebhooksConfig {
    /// Returns `true` when webhooks are enabled and have a non-empty endpoint URL.
    pub fn is_configured(&self) -> bool {
        self.enabled
            && self
                .endpoint_url
                .as_deref()
                .map_or(false, |url| !url.trim().is_empty())
    }
}

impl AlvioConfig {
    /// Loads configuration from an existing TOML file, applies `ALVIO_` environment overrides,
    /// and validates the result. Returns an error if the file does not exist.
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> AlvioResult<Self> {
        let content = fs::read_to_string(path)
            .map_err(|e| AlvioError::Config(format!("Failed to read config file: {e}")))?;
        let mut config: Self = toml::from_str(&content)
            .map_err(|e| AlvioError::Config(format!("Failed to parse TOML config: {e}")))?;
        config.apply_env_overrides()?;
        config.validate()?;
        Ok(config)
    }

    /// Loads configuration from a file path if it exists, or falls back to defaults.
    /// Environment variables prefixed with `ALVIO_` override loaded values.
    pub fn load_from_file_or_default<P: AsRef<Path>>(path: P) -> AlvioResult<Self> {
        let mut config = if path.as_ref().exists() {
            let content = fs::read_to_string(path)
                .map_err(|e| AlvioError::Config(format!("Failed to read config file: {e}")))?;
            toml::from_str(&content)
                .map_err(|e| AlvioError::Config(format!("Failed to parse TOML config: {e}")))?
        } else {
            Self::default()
        };

        config.apply_env_overrides()?;
        config.validate()?;
        Ok(config)
    }

    /// Parses and validates configuration directly from a TOML string without reading process
    /// environment variables.
    pub fn load_from_str(content: &str) -> AlvioResult<Self> {
        let config: Self = toml::from_str(content)
            .map_err(|e| AlvioError::Config(format!("Failed to parse TOML config: {e}")))?;
        config.validate()?;
        Ok(config)
    }

    /// Builds a configuration from defaults, applies `ALVIO_` environment overrides, and validates.
    pub fn from_env() -> AlvioResult<Self> {
        let mut config = Self::default();
        config.apply_env_overrides()?;
        config.validate()?;
        Ok(config)
    }

    /// Serializes this configuration into a pretty-printed TOML string.
    pub fn to_toml_string(&self) -> AlvioResult<String> {
        toml::to_string_pretty(self)
            .map_err(|e| AlvioError::Config(format!("Failed to serialize TOML config: {e}")))
    }

    /// Parses `server.bind_address` and `server.http_port` into a [`SocketAddr`].
    pub fn http_socket_addr(&self) -> AlvioResult<SocketAddr> {
        let ip: IpAddr = self.server.bind_address.parse().map_err(|e| {
            AlvioError::Config(format!(
                "Invalid server.bind_address '{}': {e}",
                self.server.bind_address
            ))
        })?;
        Ok(SocketAddr::new(ip, self.server.http_port))
    }

    /// Parses `server.bind_address` and `rtc.udp_port` into a [`SocketAddr`].
    pub fn rtc_udp_socket_addr(&self) -> AlvioResult<SocketAddr> {
        let ip: IpAddr = self.server.bind_address.parse().map_err(|e| {
            AlvioError::Config(format!(
                "Invalid server.bind_address '{}': {e}",
                self.server.bind_address
            ))
        })?;
        Ok(SocketAddr::new(ip, self.rtc.udp_port))
    }

    /// Applies overrides from the current process environment (`ALVIO_*` variables).
    pub fn apply_env_overrides(&mut self) -> AlvioResult<()> {
        self.apply_env_overrides_with(|key| env::var(key).ok())
    }

    /// Applies overrides using a custom lookup closure (useful for tests and embedded loaders).
    ///
    /// Empty or whitespace-only values are ignored so blank template entries do not erase
    /// defaults or populate optional secrets with empty strings.
    pub fn apply_env_overrides_with<F>(&mut self, mut get_var: F) -> AlvioResult<()>
    where
        F: FnMut(&str) -> Option<String>,
    {
        if let Some(val) = non_empty(get_var("ALVIO_NODE_ID")) {
            self.server.node_id = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_BIND_ADDRESS")) {
            self.server.bind_address = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_HTTP_PORT")) {
            let port = parse_env::<u16>("ALVIO_HTTP_PORT", &val)?;
            self.server.http_port = port;
            self.server.ws_port = port;
        }
        if let Some(val) = non_empty(get_var("ALVIO_WS_PORT")) {
            self.server.ws_port = parse_env::<u16>("ALVIO_WS_PORT", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_LOG_LEVEL")) {
            self.server.log_level = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_RTC_UDP_PORT")) {
            self.rtc.udp_port = parse_env::<u16>("ALVIO_RTC_UDP_PORT", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_RTC_TCP_PORT")) {
            self.rtc.tcp_port = parse_env::<u16>("ALVIO_RTC_TCP_PORT", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_RTC_USE_EXTERNAL_IP")) {
            self.rtc.use_external_ip = parse_env_bool("ALVIO_RTC_USE_EXTERNAL_IP", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_RTC_EXTERNAL_IP")) {
            self.rtc.external_ip = Some(val);
            self.rtc.use_external_ip = true;
        }
        if let Some(val) = non_empty(get_var("ALVIO_ROOM_EMPTY_TIMEOUT_SECS")) {
            self.room.empty_timeout_secs = parse_env::<u64>("ALVIO_ROOM_EMPTY_TIMEOUT_SECS", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_ROOM_MAX_PEERS")) {
            self.room.max_peers_per_room = parse_env::<usize>("ALVIO_ROOM_MAX_PEERS", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_ROOM_ENABLE_DATA_CHANNELS")) {
            self.room.enable_data_channels =
                parse_env_bool("ALVIO_ROOM_ENABLE_DATA_CHANNELS", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_AUTH_PROVIDER")) {
            self.auth.provider = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_AUTH_SECRET_KEY")) {
            self.auth.secret_key = Some(val);
        }
        if let Some(val) = non_empty(get_var("ALVIO_EGRESS_ENABLED")) {
            self.egress.enabled = parse_env_bool("ALVIO_EGRESS_ENABLED", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_STORAGE_BACKEND")) {
            self.egress.storage_backend = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_STORAGE_PATH")) {
            self.egress.local_storage_dir = val;
        }
        if let Some(val) = non_empty(get_var("ALVIO_INGRESS_ENABLED")) {
            self.ingress.enabled = parse_env_bool("ALVIO_INGRESS_ENABLED", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_INGRESS_WHIP_PORT")) {
            self.ingress.whip_port = parse_env::<u16>("ALVIO_INGRESS_WHIP_PORT", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_INGRESS_BEARER_TOKEN")) {
            self.ingress.bearer_token = Some(val);
        }
        if let Some(val) = non_empty(get_var("ALVIO_WEBHOOKS_ENABLED")) {
            self.webhooks.enabled = parse_env_bool("ALVIO_WEBHOOKS_ENABLED", &val)?;
        }
        if let Some(val) = non_empty(get_var("ALVIO_WEBHOOK_URL")) {
            self.webhooks.endpoint_url = Some(val);
        }
        if let Some(val) = non_empty(get_var("ALVIO_WEBHOOK_SECRET")) {
            self.webhooks.secret = Some(val);
        }
        Ok(())
    }

    /// Validates all configuration sections and returns the first error encountered.
    pub fn validate(&self) -> AlvioResult<()> {
        if self.server.node_id.trim().is_empty() {
            return Err(AlvioError::Config(
                "server.node_id cannot be empty".to_string(),
            ));
        }
        self.server.bind_address.parse::<IpAddr>().map_err(|e| {
            AlvioError::Config(format!(
                "Invalid server.bind_address '{}': {e}",
                self.server.bind_address
            ))
        })?;
        if self.server.http_port == 0 {
            return Err(AlvioError::Config("HTTP port cannot be 0".to_string()));
        }
        if self.server.ws_port == 0 {
            return Err(AlvioError::Config("WS port cannot be 0".to_string()));
        }
        if self.server.log_level.trim().is_empty() {
            return Err(AlvioError::Config(
                "server.log_level cannot be empty".to_string(),
            ));
        }

        if self.rtc.udp_port == 0 {
            return Err(AlvioError::Config("RTC UDP port cannot be 0".to_string()));
        }
        if self.rtc.tcp_port == 0 {
            return Err(AlvioError::Config("RTC TCP port cannot be 0".to_string()));
        }
        if let Some(ref external_ip) = self.rtc.external_ip {
            external_ip.parse::<IpAddr>().map_err(|e| {
                AlvioError::Config(format!("Invalid rtc.external_ip '{external_ip}': {e}"))
            })?;
        }
        for ice_server in &self.rtc.ice_servers {
            ice_server.validate()?;
        }

        if self.room.max_peers_per_room == 0 {
            return Err(AlvioError::Config(
                "room.max_peers_per_room must be greater than 0".to_string(),
            ));
        }

        match self.auth.provider.as_str() {
            "no_auth" => {}
            "jwt" | "api_key" => {
                let has_secret = self
                    .auth
                    .secret_key
                    .as_deref()
                    .map_or(false, |key| !key.trim().is_empty());
                if !has_secret {
                    return Err(AlvioError::Config(format!(
                        "{} auth provider selected but secret_key is not configured",
                        self.auth.provider
                    )));
                }
            }
            other => {
                return Err(AlvioError::Config(format!(
                    "Unsupported auth.provider '{other}': expected 'no_auth', 'jwt', or 'api_key'"
                )));
            }
        }

        match self.egress.storage_backend.as_str() {
            "local" => {
                if self.egress.enabled && self.egress.local_storage_dir.trim().is_empty() {
                    return Err(AlvioError::Config(
                        "egress.local_storage_dir cannot be empty when local egress is enabled"
                            .to_string(),
                    ));
                }
            }
            "s3" => {}
            other => {
                return Err(AlvioError::Config(format!(
                    "Unsupported egress.storage_backend '{other}': expected 'local' or 's3'"
                )));
            }
        }

        if self.ingress.whip_port == 0 {
            return Err(AlvioError::Config(
                "ingress.whip_port cannot be 0".to_string(),
            ));
        }

        if self.webhooks.enabled {
            let url = self.webhooks.endpoint_url.as_deref().unwrap_or_default();
            let trimmed = url.trim();
            let rest = trimmed
                .strip_prefix("https://")
                .or_else(|| trimmed.strip_prefix("http://"));
            match rest {
                Some(host) if !host.trim().is_empty() => {}
                _ => {
                    return Err(AlvioError::Config(
                        "webhooks.endpoint_url must be a valid http:// or https:// URL when webhooks are enabled"
                            .to_string(),
                    ));
                }
            }
        }

        Ok(())
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    match value {
        Some(s) if !s.trim().is_empty() => Some(s),
        _ => None,
    }
}

fn parse_env<T: std::str::FromStr>(key: &str, value: &str) -> AlvioResult<T>
where
    T::Err: fmt::Display,
{
    value
        .trim()
        .parse::<T>()
        .map_err(|e| AlvioError::Config(format!("Invalid value '{value}' for {key}: {e}")))
}

fn parse_env_bool(key: &str, value: &str) -> AlvioResult<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(AlvioError::Config(format!(
            "Invalid boolean value '{value}' for {key}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_default_config_valid() {
        let config = AlvioConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.server.http_port, 7880);
        assert_eq!(config.rtc.udp_port, 7882);
        assert_eq!(config.ingress.whip_port, 7885);
        assert!(!config.webhooks.is_configured());
    }

    #[test]
    fn test_parse_full_relay_toml_including_ingress() {
        let toml_str = r#"
[server]
node_id = "alvio-node-01"
bind_address = "0.0.0.0"
http_port = 7880
ws_port = 7880
log_level = "info"

[rtc]
udp_port = 7882
tcp_port = 7881
use_external_ip = false
ice_servers = [
    { urls = ["stun:stun.l.google.com:19302"] }
]

[room]
empty_timeout_secs = 300
max_peers_per_room = 100
enable_data_channels = true

[auth]
provider = "no_auth"

[egress]
enabled = false
storage_backend = "local"
local_storage_dir = "./recordings"

[ingress]
enabled = true
whip_port = 7895
bearer_token = "whip-secret"

[webhooks]
enabled = true
url = "https://api.example.com/webhooks/alvio"
secret = "hook-secret"
"#;

        let config = AlvioConfig::load_from_str(toml_str).unwrap();
        assert!(config.ingress.enabled);
        assert_eq!(config.ingress.whip_port, 7895);
        assert_eq!(config.ingress.bearer_token.as_deref(), Some("whip-secret"));
        assert!(config.webhooks.is_configured());
        assert_eq!(
            config.webhooks.endpoint_url.as_deref(),
            Some("https://api.example.com/webhooks/alvio")
        );

        let serialized = config.to_toml_string().unwrap();
        let reparsed = AlvioConfig::load_from_str(&serialized).unwrap();
        assert_eq!(reparsed, config);
    }

    #[test]
    fn test_socket_addr_helpers_and_missing_file() {
        let config = AlvioConfig::default();
        assert_eq!(
            config.http_socket_addr().unwrap().to_string(),
            "0.0.0.0:7880"
        );
        assert_eq!(
            config.rtc_udp_socket_addr().unwrap().to_string(),
            "0.0.0.0:7882"
        );

        let missing = Path::new("does-not-exist-alvio-config.toml");
        assert!(AlvioConfig::load_from_file(missing).is_err());
    }

    #[test]
    fn test_apply_env_overrides_with_all_vars() {
        let mut vars = HashMap::new();
        vars.insert("ALVIO_NODE_ID", "node-env");
        vars.insert("ALVIO_BIND_ADDRESS", "127.0.0.1");
        vars.insert("ALVIO_HTTP_PORT", "8080");
        vars.insert("ALVIO_WS_PORT", "8081");
        vars.insert("ALVIO_LOG_LEVEL", "debug");
        vars.insert("ALVIO_RTC_UDP_PORT", "9002");
        vars.insert("ALVIO_RTC_TCP_PORT", "9001");
        vars.insert("ALVIO_RTC_USE_EXTERNAL_IP", "false");
        vars.insert("ALVIO_RTC_EXTERNAL_IP", "203.0.113.10");
        vars.insert("ALVIO_ROOM_EMPTY_TIMEOUT_SECS", "120");
        vars.insert("ALVIO_ROOM_MAX_PEERS", "250");
        vars.insert("ALVIO_ROOM_ENABLE_DATA_CHANNELS", "no");
        vars.insert("ALVIO_AUTH_PROVIDER", "jwt");
        vars.insert("ALVIO_AUTH_SECRET_KEY", "jwt-secret");
        vars.insert("ALVIO_EGRESS_ENABLED", "true");
        vars.insert("ALVIO_STORAGE_BACKEND", "s3");
        vars.insert("ALVIO_STORAGE_PATH", "/var/recordings");
        vars.insert("ALVIO_INGRESS_ENABLED", "1");
        vars.insert("ALVIO_INGRESS_WHIP_PORT", "7999");
        vars.insert("ALVIO_INGRESS_BEARER_TOKEN", "whip-token");
        vars.insert("ALVIO_WEBHOOKS_ENABLED", "on");
        vars.insert("ALVIO_WEBHOOK_URL", "https://hooks.example.com/alvio");
        vars.insert("ALVIO_WEBHOOK_SECRET", "wh-secret");

        let mut config = AlvioConfig::default();
        config
            .apply_env_overrides_with(|key| vars.get(key).map(|v| (*v).to_string()))
            .unwrap();
        config.validate().unwrap();

        assert_eq!(config.server.node_id, "node-env");
        assert_eq!(config.server.bind_address, "127.0.0.1");
        assert_eq!(config.server.http_port, 8080);
        assert_eq!(config.server.ws_port, 8081);
        assert_eq!(config.server.log_level, "debug");
        assert_eq!(config.rtc.udp_port, 9002);
        assert_eq!(config.rtc.tcp_port, 9001);
        assert!(config.rtc.use_external_ip);
        assert_eq!(config.rtc.external_ip.as_deref(), Some("203.0.113.10"));
        assert_eq!(config.room.empty_timeout_secs, 120);
        assert_eq!(config.room.max_peers_per_room, 250);
        assert!(!config.room.enable_data_channels);
        assert_eq!(config.auth.provider, "jwt");
        assert_eq!(config.auth.secret_key.as_deref(), Some("jwt-secret"));
        assert!(config.egress.enabled);
        assert_eq!(config.egress.storage_backend, "s3");
        assert_eq!(config.egress.local_storage_dir, "/var/recordings");
        assert!(config.ingress.enabled);
        assert_eq!(config.ingress.whip_port, 7999);
        assert_eq!(config.ingress.bearer_token.as_deref(), Some("whip-token"));
        assert!(config.webhooks.enabled);
        assert_eq!(
            config.webhooks.endpoint_url.as_deref(),
            Some("https://hooks.example.com/alvio")
        );
        assert_eq!(config.webhooks.secret.as_deref(), Some("wh-secret"));
    }

    #[test]
    fn test_env_overrides_ignore_empty_and_reject_invalid() {
        let mut config = AlvioConfig::default();
        config
            .apply_env_overrides_with(|key| match key {
                "ALVIO_NODE_ID" | "ALVIO_AUTH_SECRET_KEY" | "ALVIO_WEBHOOK_URL" => {
                    Some("   ".to_string())
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(config.server.node_id, "alvio-node-01");
        assert!(config.auth.secret_key.is_none());
        assert!(config.webhooks.endpoint_url.is_none());

        assert!(config
            .apply_env_overrides_with(|key| {
                if key == "ALVIO_HTTP_PORT" {
                    Some("not-a-port".to_string())
                } else {
                    None
                }
            })
            .is_err());

        assert!(config
            .apply_env_overrides_with(|key| {
                if key == "ALVIO_WEBHOOKS_ENABLED" {
                    Some("maybe".to_string())
                } else {
                    None
                }
            })
            .is_err());
    }

    #[test]
    fn test_validation_error_paths() {
        let mut c = AlvioConfig::default();
        c.server.node_id = " ".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.server.bind_address = "not-an-ip".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.server.http_port = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.server.ws_port = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.server.log_level = "".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.rtc.udp_port = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.rtc.tcp_port = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.rtc.external_ip = Some("invalid".into());
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.rtc.ice_servers = vec![IceServerConfig::stun("ftp://bad")];
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.room.max_peers_per_room = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.auth.provider = "jwt".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.auth.provider = "api_key".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.auth.provider = "oauth".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.egress.storage_backend = "gcs".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.egress.enabled = true;
        c.egress.local_storage_dir = "".into();
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.ingress.whip_port = 0;
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.webhooks.enabled = true;
        c.webhooks.endpoint_url = Some("ftp://hooks.example.com".into());
        assert!(c.validate().is_err());

        let mut c = AlvioConfig::default();
        c.webhooks.enabled = true;
        c.webhooks.endpoint_url = Some("https://".into());
        assert!(c.validate().is_err());
    }

    #[test]
    fn test_debug_redacts_secrets() {
        let config = AlvioConfig {
            auth: AuthConfig {
                provider: "jwt".into(),
                secret_key: Some("auth-secret-value".into()),
            },
            ingress: IngressConfig {
                enabled: true,
                whip_port: 7885,
                bearer_token: Some("whip-secret-value".into()),
            },
            webhooks: WebhooksConfig {
                enabled: true,
                endpoint_url: Some("https://example.com/hook".into()),
                secret: Some("webhook-secret-value".into()),
            },
            ..AlvioConfig::default()
        };

        let dbg = format!("{config:?}");
        assert!(!dbg.contains("auth-secret-value"));
        assert!(!dbg.contains("whip-secret-value"));
        assert!(!dbg.contains("webhook-secret-value"));
        assert!(dbg.contains("[REDACTED]"));
    }
}
