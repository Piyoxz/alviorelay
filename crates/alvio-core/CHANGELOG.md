# Changelog

All notable changes to `alvio-core` are documented in this file.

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
