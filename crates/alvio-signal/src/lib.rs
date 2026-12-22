pub mod auth;
pub mod bridge;
pub mod handler;
pub mod registry;
pub mod server;

pub use alvio_protocol::PeerRole;
pub use auth::{AlvioJwtClaims, AuthVerifier, VerifiedIdentity};
pub use bridge::MediaBridge;
pub use handler::SignalState;
pub use registry::{PeerSession, RoomRegistry, RoomSession, PEER_CHANNEL_CAPACITY};
pub use server::{
    create_signaling_router, create_signaling_router_with_bridge,
    create_signaling_router_with_config, create_signaling_routes_without_health,
};
