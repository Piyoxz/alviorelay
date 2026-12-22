# alvio-client-core

> **Cross-platform Rust client engine and C-ABI FFI bindings for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-client-core.svg)](https://crates.io/crates/alvio-client-core)
[![docs.rs](https://docs.rs/alvio-client-core/badge.svg)](https://docs.rs/alvio-client-core)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Native client engine powering desktop, mobile, and embedded integrations (Rust or C-ABI FFI). For browser apps, use **`@alviorelay/client`** (`clients/web`). For the server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)**.

## Installation

```toml
[dependencies]
alvio-client-core = "0.4.0"
```

## Actual Exported C-ABI Functions (`src/ffi.rs`)

```c
AlvioClientHandle* alvio_client_create(const char* version);
void               alvio_client_destroy(AlvioClientHandle* handle);
int32_t            alvio_client_state(AlvioClientHandle* handle);
int32_t            alvio_client_join(AlvioClientHandle* handle, const char* room_id, const char* peer_name);
int32_t            alvio_client_publish_track(AlvioClientHandle* handle, int32_t kind, const char* source);
int32_t            alvio_client_send_data(AlvioClientHandle* handle, const char* payload, bool reliable);
int32_t            alvio_client_leave(AlvioClientHandle* handle);
char*              alvio_client_poll_event(AlvioClientHandle* handle);
void               alvio_client_free_string(char* ptr);
```

- `alvio_client_state` returns: `0` Disconnected, `1` Connecting, `2` Connected, `3` InRoom, `4` Reconnecting, `5` Failed, `-1` null handle.
- `kind`: `0` = Audio, `1` = Video.
- Free non-null strings from `alvio_client_poll_event` using `alvio_client_free_string`.

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
