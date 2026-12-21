use crate::supervisor::OutputFormat;
use alvio_core::RoomId;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Execution engine used to mux or composite an egress recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EgressEngine {
    /// Automatically selects pure-Rust zero-FFmpeg WebM for single-stream WebM recordings,
    /// and isolated FFmpeg for MP4, HLS, or multi-participant composited layouts.
    #[default]
    Auto,
    /// Pure-Rust zero-dependency EBML/WebM direct RTP muxer (no FFmpeg process required).
    NativeWebm,
    /// Process-isolated FFmpeg worker over localhost UDP RTP/SDP loopback.
    Ffmpeg,
}

/// Visual layout mode for egress recordings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EgressLayout {
    /// Single-stream direct remux (lowest CPU / memory overhead).
    #[default]
    Single,
    /// Balanced multi-participant grid layout (`1x1` up to `3x3`, up to 9 slots).
    Grid,
    /// Active speaker spotlight (75% primary canvas + 25% vertical participant rail).
    Speaker,
}

fn default_grid_slots() -> usize {
    4
}

fn default_canvas_width() -> u32 {
    1280
}

fn default_canvas_height() -> u32 {
    720
}

/// Configuration for initiating an egress recording session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingConfig {
    pub room_id: RoomId,
    pub format: OutputFormat,
    pub destination_path: String,
    pub record_audio: bool,
    pub record_video: bool,
    #[serde(default)]
    pub engine: EgressEngine,
    #[serde(default)]
    pub layout: EgressLayout,
    #[serde(default = "default_grid_slots")]
    pub grid_slots: usize,
    #[serde(default = "default_canvas_width")]
    pub width: u32,
    #[serde(default = "default_canvas_height")]
    pub height: u32,
}

impl RecordingConfig {
    pub fn mp4(room_id: impl Into<RoomId>, destination_path: impl Into<String>) -> Self {
        Self {
            room_id: room_id.into(),
            format: OutputFormat::Mp4,
            destination_path: destination_path.into(),
            record_audio: true,
            record_video: true,
            engine: EgressEngine::Auto,
            layout: EgressLayout::Single,
            grid_slots: default_grid_slots(),
            width: default_canvas_width(),
            height: default_canvas_height(),
        }
    }

    pub fn webm(room_id: impl Into<RoomId>, destination_path: impl Into<String>) -> Self {
        Self {
            room_id: room_id.into(),
            format: OutputFormat::WebM,
            destination_path: destination_path.into(),
            record_audio: true,
            record_video: true,
            engine: EgressEngine::Auto,
            layout: EgressLayout::Single,
            grid_slots: default_grid_slots(),
            width: default_canvas_width(),
            height: default_canvas_height(),
        }
    }

    /// Zero-FFmpeg pure-Rust WebM recording configuration.
    pub fn native_webm(room_id: impl Into<RoomId>, destination_path: impl Into<String>) -> Self {
        Self {
            room_id: room_id.into(),
            format: OutputFormat::WebM,
            destination_path: destination_path.into(),
            record_audio: true,
            record_video: true,
            engine: EgressEngine::NativeWebm,
            layout: EgressLayout::Single,
            grid_slots: 1,
            width: default_canvas_width(),
            height: default_canvas_height(),
        }
    }

    /// Multi-participant grid composited MP4 recording configuration via isolated FFmpeg.
    pub fn grid_mp4(
        room_id: impl Into<RoomId>,
        destination_path: impl Into<String>,
        grid_slots: usize,
    ) -> Self {
        Self {
            room_id: room_id.into(),
            format: OutputFormat::Mp4,
            destination_path: destination_path.into(),
            record_audio: true,
            record_video: true,
            engine: EgressEngine::Ffmpeg,
            layout: EgressLayout::Grid,
            grid_slots: grid_slots.clamp(1, 9),
            width: default_canvas_width(),
            height: default_canvas_height(),
        }
    }

    /// Active-speaker spotlight MP4 recording configuration via isolated FFmpeg.
    pub fn speaker_mp4(
        room_id: impl Into<RoomId>,
        destination_path: impl Into<String>,
        grid_slots: usize,
    ) -> Self {
        Self {
            room_id: room_id.into(),
            format: OutputFormat::Mp4,
            destination_path: destination_path.into(),
            record_audio: true,
            record_video: true,
            engine: EgressEngine::Ffmpeg,
            layout: EgressLayout::Speaker,
            grid_slots: grid_slots.clamp(1, 9),
            width: default_canvas_width(),
            height: default_canvas_height(),
        }
    }
}

/// Lifecycle state of an active or completed recording session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordingStatus {
    Starting,
    Active {
        started_at: u64,
    },
    Stopping,
    Completed {
        started_at: u64,
        ended_at: u64,
        duration_secs: u64,
        destination_path: String,
    },
    Failed {
        reason: String,
    },
}

/// Final summary output of a completed recording session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingOutput {
    pub session_id: String,
    pub room_id: RoomId,
    pub format: OutputFormat,
    pub destination_path: String,
    pub duration_secs: u64,
    pub bytes_captured: u64,
    pub packets_captured: u64,
}

pub fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
