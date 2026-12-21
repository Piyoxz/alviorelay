//! Core domain types, typed errors, and configuration loader for the
//! [AlvioRelay](https://github.com/Piyoxz/alviorelay) WebRTC SFU.
//!
//! `alvio-core` contains zero `unsafe` code, keeps dependencies minimal, and supports
//! feature-gating for configuration loading (`config`, enabled by default) and UUID-based
//! identifier generation (`uuid`).
//!
//! # Quick Example
//!
//! ```
//! use alvio_core::{PeerId, RoomId, StreamKind, StreamLayer, TrackId};
//! use std::collections::HashMap;
//!
//! let room = RoomId::try_new("engineering-sync")?;
//! let peer = PeerId::try_new("alice")?;
//! let track = TrackId::try_new("cam-01")?;
//!
//! // Zero-allocation lookup by `&str` via `Borrow<str>`
//! let mut rooms = HashMap::new();
//! rooms.insert(room.clone(), vec![(peer, track)]);
//! assert!(rooms.contains_key("engineering-sync"));
//!
//! // Simulcast layer helpers
//! assert_eq!(StreamKind::ScreenAudio.as_str(), "screen_audio");
//! assert_eq!(StreamLayer::from_rid("h"), Some(StreamLayer::Medium));
//! # Ok::<(), alvio_core::AlvioError>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "config")]
#[cfg_attr(docsrs, doc(cfg(feature = "config")))]
pub mod config;
pub mod error;
pub mod types;

#[cfg(feature = "config")]
#[cfg_attr(docsrs, doc(cfg(feature = "config")))]
pub use config::{
    AlvioConfig, AuthConfig, EgressConfig, IngressConfig, RoomConfig, RtcConfig, ServerConfig,
    WebhooksConfig,
};
pub use error::{AlvioError, AlvioResult, ErrorDetail, ErrorResponse};
pub use types::{
    AudioCodec, ConnectionState, IceServerConfig, NodeId, PeerId, RoomId, SessionId,
    SimulcastProfile, StreamKind, StreamLayer, TrackId, VideoCodec, MAX_IDENTIFIER_LEN,
};
