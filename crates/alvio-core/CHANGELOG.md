# Changelog

All notable changes to `alvio-core` are documented in this file.

## [0.2.1] - 2026-12-21

### Fixed
- Fixed `ALVIO_RTC_USE_EXTERNAL_IP=false` being silently overridden when `ALVIO_RTC_EXTERNAL_IP` was also set (now `ALVIO_RTC_EXTERNAL_IP` applies before `ALVIO_RTC_USE_EXTERNAL_IP`).
- Trimmed non-secret string environment variables (`node_id`, `bind_address`, `log_level`, `external_ip`, `auth.provider`, `storage_backend`, `local_storage_dir`, `endpoint_url`) to handle Windows/Docker trailing spaces and CRLF cleanly.
- Caught misconfiguration where `rtc.use_external_ip = true` without a valid `rtc.external_ip`.
- Hardened `IceServerConfig::validate()` to reject control characters, embedded whitespace, invalid host/port literals (including port `0` and out-of-range ports), whitespace-only credentials, and half-configured username/credential pairs; added IPv6 bracket and `?transport=...` query support.
- Updated `IceServerConfig::is_turn()` to trim leading/trailing whitespace consistently with `validate()`.
- Hardened `webhooks.endpoint_url` validation to reject control characters, embedded whitespace, empty authorities, and invalid host/port syntax (including port `0`), with case-insensitive `http://`/`https://` and bracketed IPv6 support.
- Fixed TOCTOU in `AlvioConfig::load_from_file_or_default()` by falling back to defaults only on `io::ErrorKind::NotFound` and propagating other I/O errors with file path context.
- Cleared Clippy lints (`manual_range_contains`, `unnecessary_map_or`, `useless_vec`) and updated yanked lockfile crates (`pin-project-lite` `0.2.19`, `serde*` `1.0.230`).

### Added
- Identifier boundary helpers on `RoomId`, `PeerId`, `TrackId`, `SessionId`, and `NodeId`: `validate()`, `is_url_safe()`, and `try_new_url_safe()`.
- `IceServerConfig::with_url()` and `.redacted()`, plus `.redacted()` on `AlvioConfig`, `RtcConfig`, `AuthConfig`, `IngressConfig`, and `WebhooksConfig` for safe admin/log serialization.
- `AudioCodec` (`Opus`, `Pcmu`, `Pcma`), `VideoCodec` (`Vp8`, `Vp9`, `H264`, `Av1`), and `SimulcastProfile` with MIME types, clock rates, channels, serde, `Display`, `FromStr`, and `standard_presets()`.
- `StreamLayer::for_bitrate(bitrate_bps, low_max_bps, mid_max_bps)`.
- `AlvioError::is_server_error()` and `AlvioError::is_not_found()`.
- `AlvioConfig::validate_all()`, `load_from_str_with_env()`, `sample_toml()`, `ws_socket_addr()`, `rtc_tcp_socket_addr()`, and `ingress_whip_socket_addr()`.
- Added `#[serde(default, skip_serializing_if = "Option::is_none")]` to `RtcConfig::external_ip` and `AuthConfig::secret_key` for consistent serialization.

## [0.2.0] - 2026-12-21

### Added
- Optional Cargo features: `config` (default, gates `toml` and `alvio_core::config`) and `uuid` (adds `generate()` helpers to typed IDs).
- New typed identifiers `SessionId` and `NodeId`, plus `try_new()`, `into_inner()`, `len()`, `is_empty()`, `AsRef<str>`, `Borrow<str>`, `FromStr`, `PartialOrd`/`Ord`, transparent `serde`, and string `PartialEq` across all 5 IDs (`RoomId`, `PeerId`, `TrackId`, `SessionId`, `NodeId`).
- `StreamKind` helpers (`as_str`, `is_audio`, `is_video`, `is_screen`, `FromStr`).
- `StreamLayer` helpers (`Default`, `ALL`, `as_str`, `rid`, `from_rid`, `step_down`, `step_up`, `FromStr`).
- `ConnectionState` helpers (`Default`, `Hash`, `as_str`, `is_connected`, `is_terminal`, `Display`, `FromStr`).
- `IceServerConfig` constructors (`stun`, `turn`, `google_stun`), `is_turn()`, `validate()`, and secret-redacting `Debug`.
- `IngressConfig` added to `AlvioConfig` (matching `[ingress]` in `alvio-relay.toml`).
- `AlvioConfig` helpers: `load_from_file`, `load_from_str`, `from_env`, `to_toml_string`, `http_socket_addr`, `rtc_udp_socket_addr`, and `apply_env_overrides_with`.
- Full `ALVIO_*` environment variable coverage matching `.env.example`, room, RTC, WS, and ingress fields.
- `WebhooksConfig::is_configured()` and `url` serde alias on `endpoint_url`.
- `AlvioError::Validation`, `http_status_code()`, `is_retryable()`, `is_client_error()`, `to_response()`, `From<AlvioError> for ErrorResponse`, and `ErrorDetail::retryable`.
- `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, crate/module documentation, runnable `examples/basic.rs`, and crates.io metadata (`rust-version`, `documentation`, `keywords`, `categories`).

### Changed
- **Breaking**: `AlvioError` is now `#[non_exhaustive]` and derives `Clone, PartialEq, Eq`.
- **Breaking**: `AlvioConfig::apply_env_overrides` now returns `AlvioResult<()>` and rejects malformed numeric/boolean environment values instead of silently ignoring them.
- **Breaking**: `StreamKind::ScreenAudio` now serializes as `"screen_audio"` (matching `Display`) while still accepting legacy `"screenaudio"` on deserialization.
- **Breaking**: `ErrorDetail` now includes `retryable: bool` (defaults to `false` when absent in incoming JSON).
- `AuthConfig`, `IngressConfig`, and `WebhooksConfig` now redact secrets in `Debug` output.
- Expanded `AlvioConfig::validate()` to check `node_id`, `bind_address`, `ws_port`, `log_level`, `tcp_port`, `external_ip`, `ice_servers`, `max_peers_per_room`, `auth.provider`, `egress.storage_backend`, `ingress.whip_port`, and enabled webhook URLs.
- Rewrote `README.md` with accurate badges, verified API examples, feature flags, and environment variable documentation.

### Removed
- Removed unused dependencies `bytes` and `tracing`; moved `serde_json` to `[dev-dependencies]`.
- Removed redundant `homepage.workspace = true` from `Cargo.toml`.

## [0.1.1] - 2026-09-19

### Changed
- Explicitly linked `README.md` in `Cargo.toml` for crates.io rendering.

## [0.1.0] - 2026-09-18

### Added
- Initial release with `RoomId`, `PeerId`, `TrackId`, `StreamKind`, `StreamLayer`, `ConnectionState`, `IceServerConfig`, `AlvioConfig`, and `AlvioError`.
