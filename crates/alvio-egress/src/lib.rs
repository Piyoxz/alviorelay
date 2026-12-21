pub mod error;
pub mod layout;
pub mod manager;
pub mod native_webm;
pub mod rtp_bridge;
pub mod session;
pub mod supervisor;
pub mod tap;

pub use error::{EgressError, EgressResult};
pub use layout::{
    build_grid_filter_complex, build_speaker_filter_complex, compute_grid_geometry, GridGeometry,
    GridTile,
};
pub use manager::RecordingManager;
pub use native_webm::{NativeWebmMuxer, Vp8Depacketizer};
pub use rtp_bridge::{
    generate_rtp_sdp, resolve_egress_engine, EgressWorkerOptions, LiveEgressWorker, RtpSdpConfig,
};
pub use session::{EgressEngine, EgressLayout, RecordingConfig, RecordingOutput, RecordingStatus};
pub use supervisor::{FfmpegCommandBuilder, FfmpegSupervisor, OutputFormat};
pub use tap::MediaTap;
