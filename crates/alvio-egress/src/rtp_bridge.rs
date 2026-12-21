//! Hybrid egress worker supporting both Pure-Rust zero-FFmpeg WebM muxing and
//! process-isolated FFmpeg RTP/SDP remuxing & multi-participant Grid/Speaker compositing.

use crate::error::EgressResult;
use crate::native_webm::NativeWebmMuxer;
use crate::session::{EgressEngine, EgressLayout};
use crate::supervisor::{FfmpegCommandBuilder, FfmpegSupervisor, OutputFormat};
use alvio_storage::StorageBackend;
use alvio_webrtc::AlvioRtpPacket;
use bytes::Bytes;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};
use uuid::Uuid;

/// SDP media descriptor parameters fed into FFmpeg for isolated RTP remuxing.
#[derive(Debug, Clone)]
pub struct RtpSdpConfig {
    pub audio_port: u16,
    pub video_port: Option<u16>,
    pub audio_pt: u8,
    pub video_pt: u8,
    pub video_codec: String,
}

impl Default for RtpSdpConfig {
    fn default() -> Self {
        Self {
            audio_port: 5004,
            video_port: Some(5006),
            audio_pt: 111,
            video_pt: 96,
            video_codec: "VP8".to_string(),
        }
    }
}

/// Tuning options controlling hybrid egress engine selection and layout compositing.
#[derive(Debug, Clone)]
pub struct EgressWorkerOptions {
    pub engine: EgressEngine,
    pub layout: EgressLayout,
    pub grid_slots: usize,
    pub width: u32,
    pub height: u32,
    pub audio_pt: u8,
    pub video_pt: u8,
}

impl Default for EgressWorkerOptions {
    fn default() -> Self {
        Self {
            engine: EgressEngine::Auto,
            layout: EgressLayout::Single,
            grid_slots: 4,
            width: 1280,
            height: 720,
            audio_pt: 111,
            video_pt: 96,
        }
    }
}

/// Generates a valid RFC 4566 SDP descriptor targeting localhost UDP RTP sockets.
pub fn generate_rtp_sdp(cfg: &RtpSdpConfig) -> String {
    let mut sdp = String::from(
        "v=0\r\n\
         o=- 0 0 IN IP4 127.0.0.1\r\n\
         s=AlvioRelay Egress\r\n\
         c=IN IP4 127.0.0.1\r\n\
         t=0 0\r\n",
    );

    if cfg.audio_port > 0 {
        sdp.push_str(&format!(
            "m=audio {} RTP/AVP {}\r\n\
             a=rtpmap:{} opus/48000/2\r\n",
            cfg.audio_port, cfg.audio_pt, cfg.audio_pt
        ));
    }

    if let Some(video_port) = cfg.video_port {
        if video_port > 0 {
            sdp.push_str(&format!(
                "m=video {} RTP/AVP {}\r\n\
                 a=rtpmap:{} {}/90000\r\n",
                video_port, cfg.video_pt, cfg.video_pt, cfg.video_codec
            ));
        }
    }

    sdp
}

/// Resolves the effective runtime engine from user request, container format, and layout mode.
pub fn resolve_egress_engine(
    requested: EgressEngine,
    format: OutputFormat,
    layout: EgressLayout,
) -> EgressEngine {
    match requested {
        EgressEngine::NativeWebm => EgressEngine::NativeWebm,
        EgressEngine::Ffmpeg => EgressEngine::Ffmpeg,
        EgressEngine::Auto => {
            if format == OutputFormat::WebM && layout == EgressLayout::Single {
                EgressEngine::NativeWebm
            } else {
                EgressEngine::Ffmpeg
            }
        }
    }
}

/// Background worker running either pure-Rust WebM muxing or isolated FFmpeg remux/compositing.
pub struct LiveEgressWorker {
    handle: JoinHandle<EgressResult<Option<u64>>>,
    is_mock: bool,
    active_engine: EgressEngine,
    active_layout: EgressLayout,
    sdp_paths: Vec<PathBuf>,
    temp_output_path: Option<PathBuf>,
}

impl LiveEgressWorker {
    /// Spawns a worker using default hybrid engine rules (`Auto` + `Single` layout).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        session_id: String,
        format: OutputFormat,
        destination_path: String,
        record_audio: bool,
        record_video: bool,
        rx: mpsc::Receiver<AlvioRtpPacket>,
        storage: Arc<dyn StorageBackend>,
    ) -> EgressResult<Self> {
        Self::spawn_with_options(
            session_id,
            format,
            destination_path,
            record_audio,
            record_video,
            EgressWorkerOptions::default(),
            rx,
            storage,
        )
    }

    /// Spawns a hybrid egress worker with explicit engine, layout, and canvas parameters.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_with_options(
        session_id: String,
        format: OutputFormat,
        destination_path: String,
        record_audio: bool,
        record_video: bool,
        options: EgressWorkerOptions,
        mut rx: mpsc::Receiver<AlvioRtpPacket>,
        storage: Arc<dyn StorageBackend>,
    ) -> EgressResult<Self> {
        let effective_engine = resolve_egress_engine(options.engine, format, options.layout);

        if effective_engine == EgressEngine::NativeWebm {
            let width = options.width;
            let height = options.height;
            let audio_pt = options.audio_pt;
            let video_pt = options.video_pt;

            let handle = tokio::spawn(async move {
                let mut muxer = NativeWebmMuxer::new(
                    record_audio,
                    record_video,
                    width,
                    height,
                    audio_pt,
                    video_pt,
                );
                while let Some(pkt) = rx.recv().await {
                    muxer.push_rtp_packet(&pkt);
                }

                let frames = muxer.frames_written();
                let data = muxer.finish();
                if data.is_empty() {
                    return Ok(None);
                }

                let size = data.len() as u64;
                storage.put(&destination_path, data).await.map_err(|e| {
                    crate::error::EgressError::Ffmpeg(format!(
                        "Failed uploading pure-Rust WebM recording: {e}"
                    ))
                })?;
                info!(
                    session = %session_id,
                    dest = %destination_path,
                    size,
                    frames,
                    "Uploaded pure-Rust NativeWebM recording to storage (zero FFmpeg)"
                );
                Ok(Some(size))
            });

            return Ok(Self {
                handle,
                is_mock: false,
                active_engine: EgressEngine::NativeWebm,
                active_layout: EgressLayout::Single,
                sdp_paths: Vec::new(),
                temp_output_path: None,
            });
        }

        // Isolated FFmpeg engine (Single direct remux or Grid/Speaker multi-SSRC composite).
        let nonce = Uuid::new_v4().simple();
        let temp_dir = std::env::temp_dir();
        let temp_output_path = temp_dir.join(format!(
            "alvio_egress_{session_id}_{nonce}.{}",
            format.extension()
        ));
        let out_str = temp_output_path.to_string_lossy().into_owned();

        let slot_count = match options.layout {
            EgressLayout::Single => 1,
            EgressLayout::Grid | EgressLayout::Speaker => options.grid_slots.clamp(1, 9),
        };

        let mut sdp_paths = Vec::with_capacity(slot_count);
        let mut sdp_strs = Vec::with_capacity(slot_count);
        let mut audio_addrs: Vec<Option<SocketAddr>> = Vec::with_capacity(slot_count);
        let mut video_addrs: Vec<Option<SocketAddr>> = Vec::with_capacity(slot_count);

        for slot in 0..slot_count {
            let audio_port = if record_audio || !record_video {
                allocate_free_udp_port()?
            } else {
                0
            };
            let video_port = if record_video {
                Some(allocate_free_udp_port()?)
            } else {
                None
            };

            let sdp_cfg = RtpSdpConfig {
                audio_port,
                video_port,
                audio_pt: options.audio_pt,
                video_pt: options.video_pt,
                video_codec: "VP8".to_string(),
            };
            let sdp_path = temp_dir.join(format!("alvio_egress_{session_id}_{nonce}_s{slot}.sdp"));
            std::fs::write(&sdp_path, generate_rtp_sdp(&sdp_cfg))?;

            sdp_strs.push(sdp_path.to_string_lossy().into_owned());
            sdp_paths.push(sdp_path);
            audio_addrs.push((audio_port > 0).then(|| {
                format!("127.0.0.1:{audio_port}")
                    .parse()
                    .expect("valid addr")
            }));
            video_addrs
                .push(video_port.map(|p| format!("127.0.0.1:{p}").parse().expect("valid addr")));
        }

        let args = if matches!(options.layout, EgressLayout::Single) {
            FfmpegCommandBuilder::build_rtp_sdp_args(&sdp_strs[0], format, &out_str, record_video)
        } else {
            FfmpegCommandBuilder::build_composite_args(
                &sdp_strs,
                options.layout,
                format,
                &out_str,
                record_audio || !record_video,
                record_video,
                options.width,
                options.height,
            )
        };

        let mut supervisor = FfmpegSupervisor::spawn_with_args(args, format, &out_str)?;
        let is_mock = supervisor.is_mock();
        let worker_sdp_paths = sdp_paths.clone();
        let worker_out_path = temp_output_path.clone();
        let audio_pt = options.audio_pt;

        let handle = tokio::spawn(async move {
            let mut packets_sent = 0u64;
            let mut ssrc_to_slot: HashMap<u32, usize> = HashMap::new();
            let mut next_slot = 0usize;

            if !is_mock {
                match UdpSocket::bind("127.0.0.1:0").await {
                    Ok(sender) => {
                        while let Some(pkt) = rx.recv().await {
                            let slot = if slot_count == 1 {
                                0
                            } else {
                                *ssrc_to_slot.entry(pkt.header.ssrc).or_insert_with(|| {
                                    let assigned = next_slot % slot_count;
                                    next_slot += 1;
                                    assigned
                                })
                            };

                            let is_audio = pkt.header.payload_type == audio_pt || !record_video;
                            let target = if is_audio {
                                audio_addrs[slot]
                            } else {
                                video_addrs[slot].or(audio_addrs[slot])
                            };
                            if let Some(dest) = target {
                                let raw = pkt.serialize();
                                if let Err(e) = sender.send_to(&raw, dest).await {
                                    debug!(%dest, error = %e, "Failed forwarding RTP packet to FFmpeg");
                                } else {
                                    packets_sent += 1;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        warn!(error = %e, "Failed to bind loopback UDP socket for egress worker");
                        while rx.recv().await.is_some() {}
                    }
                }
            } else {
                while rx.recv().await.is_some() {
                    packets_sent += 1;
                }
            }

            if let Err(e) = supervisor.stop_graceful().await {
                warn!(session = %session_id, error = %e, "FFmpeg graceful stop reported error");
            }

            let mut uploaded_bytes: Option<u64> = None;
            if !is_mock
                && tokio::fs::try_exists(&worker_out_path)
                    .await
                    .unwrap_or(false)
            {
                match tokio::fs::read(&worker_out_path).await {
                    Ok(data) if !data.is_empty() => {
                        let size = data.len() as u64;
                        match storage.put(&destination_path, Bytes::from(data)).await {
                            Ok(_) => {
                                info!(
                                    session = %session_id,
                                    dest = %destination_path,
                                    size,
                                    packets_sent,
                                    slot_count,
                                    "Uploaded egress recording to storage"
                                );
                                uploaded_bytes = Some(size);
                            }
                            Err(e) => {
                                warn!(session = %session_id, error = %e, "Failed uploading egress output");
                            }
                        }
                    }
                    Ok(_) => {
                        debug!(session = %session_id, "FFmpeg produced empty output file; skipping upload");
                    }
                    Err(e) => {
                        warn!(session = %session_id, error = %e, "Failed reading FFmpeg output file");
                    }
                }
            }

            for path in worker_sdp_paths {
                let _ = tokio::fs::remove_file(path).await;
            }
            let _ = tokio::fs::remove_file(&worker_out_path).await;
            Ok(uploaded_bytes)
        });

        Ok(Self {
            handle,
            is_mock,
            active_engine: EgressEngine::Ffmpeg,
            active_layout: options.layout,
            sdp_paths,
            temp_output_path: Some(temp_output_path),
        })
    }

    /// Awaits worker shutdown, upload completion, and temporary file cleanup.
    pub async fn finish(self) -> EgressResult<Option<u64>> {
        match self.handle.await {
            Ok(res) => res,
            Err(e) => {
                for path in self.sdp_paths {
                    let _ = tokio::fs::remove_file(path).await;
                }
                if let Some(out) = self.temp_output_path {
                    let _ = tokio::fs::remove_file(out).await;
                }
                Err(crate::error::EgressError::Ffmpeg(format!(
                    "Egress worker task panicked or was cancelled: {e}"
                )))
            }
        }
    }

    pub fn is_mock(&self) -> bool {
        self.is_mock
    }

    pub fn active_engine(&self) -> EgressEngine {
        self.active_engine
    }

    pub fn active_layout(&self) -> EgressLayout {
        self.active_layout
    }
}

fn allocate_free_udp_port() -> EgressResult<u16> {
    let sock = std::net::UdpSocket::bind("127.0.0.1:0")?;
    Ok(sock.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tap::MediaTap;
    use alvio_storage::LocalStorage;
    use alvio_webrtc::RtpHeader;

    #[test]
    fn test_generate_rtp_sdp_audio_and_video() {
        let sdp = generate_rtp_sdp(&RtpSdpConfig {
            audio_port: 5004,
            video_port: Some(5006),
            audio_pt: 111,
            video_pt: 96,
            video_codec: "VP8".to_string(),
        });
        assert!(sdp.contains("v=0"));
        assert!(sdp.contains("m=audio 5004 RTP/AVP 111"));
        assert!(sdp.contains("a=rtpmap:111 opus/48000/2"));
        assert!(sdp.contains("m=video 5006 RTP/AVP 96"));
        assert!(sdp.contains("a=rtpmap:96 VP8/90000"));
    }

    #[test]
    fn test_resolve_egress_engine() {
        assert_eq!(
            resolve_egress_engine(EgressEngine::Auto, OutputFormat::WebM, EgressLayout::Single),
            EgressEngine::NativeWebm
        );
        assert_eq!(
            resolve_egress_engine(EgressEngine::Auto, OutputFormat::WebM, EgressLayout::Grid),
            EgressEngine::Ffmpeg
        );
        assert_eq!(
            resolve_egress_engine(EgressEngine::Auto, OutputFormat::Mp4, EgressLayout::Single),
            EgressEngine::Ffmpeg
        );
        assert_eq!(
            resolve_egress_engine(
                EgressEngine::NativeWebm,
                OutputFormat::WebM,
                EgressLayout::Single
            ),
            EgressEngine::NativeWebm
        );
    }

    #[tokio::test]
    async fn test_live_egress_worker_spawn_and_finish_cleanly() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "alvio_live_egress_test_{}",
            Uuid::new_v4().simple()
        ));
        let storage: Arc<dyn StorageBackend> = Arc::new(LocalStorage::new(&tmp_dir));
        let (tap, rx) = MediaTap::new(64);

        let worker = LiveEgressWorker::spawn(
            "rec_unit_1".to_string(),
            OutputFormat::WebM,
            "room/test.webm".to_string(),
            true,
            false,
            rx,
            Arc::clone(&storage),
        )
        .expect("worker spawn should succeed");

        assert_eq!(worker.active_engine(), EgressEngine::NativeWebm);
        assert!(!worker.is_mock());

        tap.push_packet(AlvioRtpPacket {
            header: RtpHeader {
                version: 2,
                has_padding: false,
                has_extension: false,
                csrc_count: 0,
                marker: false,
                payload_type: 111,
                sequence_number: 1,
                timestamp: 960,
                ssrc: 0x1234,
            },
            payload: Bytes::from_static(&[0xF8, 0xFF, 0xFE]),
        });
        tap.close();
        drop(tap);

        let uploaded = worker.finish().await.expect("finish should succeed");
        assert!(uploaded.unwrap_or(0) > 0);
        assert!(storage.exists("room/test.webm").await.unwrap());
        let bytes = storage.get("room/test.webm").await.unwrap();
        assert_eq!(&bytes[0..4], &[0x1A, 0x45, 0xDF, 0xA3]);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[tokio::test]
    async fn test_grid_layout_worker_spawns_and_cleans_up() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "alvio_grid_egress_test_{}",
            Uuid::new_v4().simple()
        ));
        let storage: Arc<dyn StorageBackend> = Arc::new(LocalStorage::new(&tmp_dir));
        let (tap, rx) = MediaTap::new(64);

        let worker = LiveEgressWorker::spawn_with_options(
            "rec_grid_1".to_string(),
            OutputFormat::Mp4,
            "room/grid.mp4".to_string(),
            true,
            true,
            EgressWorkerOptions {
                engine: EgressEngine::Ffmpeg,
                layout: EgressLayout::Grid,
                grid_slots: 4,
                width: 640,
                height: 360,
                audio_pt: 111,
                video_pt: 96,
            },
            rx,
            storage,
        )
        .expect("grid worker spawn should succeed");

        assert_eq!(worker.active_engine(), EgressEngine::Ffmpeg);
        assert_eq!(worker.active_layout(), EgressLayout::Grid);

        for ssrc in [101u32, 202u32] {
            tap.push_packet(AlvioRtpPacket {
                header: RtpHeader {
                    version: 2,
                    has_padding: false,
                    has_extension: false,
                    csrc_count: 0,
                    marker: false,
                    payload_type: 111,
                    sequence_number: 1,
                    timestamp: 960,
                    ssrc,
                },
                payload: Bytes::from_static(&[0xF8, 0xFF, 0xFE]),
            });
        }
        tap.close();
        drop(tap);

        let _ = worker
            .finish()
            .await
            .expect("grid worker should finish cleanly");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
