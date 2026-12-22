//! Hybrid egress worker supporting both Pure-Rust zero-FFmpeg WebM muxing and
//! process-isolated FFmpeg RTP/SDP remuxing, Grid/Speaker compositing, HLS upload, and RTMP push.

use crate::error::{EgressError, EgressResult};
use crate::native_webm::NativeWebmMuxer;
use crate::session::{EgressEngine, EgressLayout};
use crate::supervisor::{FfmpegCommandBuilder, FfmpegSupervisor, OutputFormat};
use alvio_storage::StorageBackend;
use alvio_webrtc::AlvioRtpPacket;
use bytes::Bytes;
use std::collections::{HashMap, HashSet};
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
    pub rtmp_url: Option<String>,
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
            rtmp_url: None,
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
    if format == OutputFormat::Rtmp {
        return EgressEngine::Ffmpeg;
    }
    match requested {
        EgressEngine::NativeWebm => {
            if format == OutputFormat::WebM && layout == EgressLayout::Single {
                EgressEngine::NativeWebm
            } else {
                EgressEngine::Ffmpeg
            }
        }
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
            let nonce = Uuid::new_v4().simple();
            let temp_webm =
                std::env::temp_dir().join(format!("alvio_native_{session_id}_{nonce}.webm"));

            let handle = tokio::spawn(async move {
                let mut muxer = NativeWebmMuxer::new_to_file(
                    &temp_webm,
                    record_audio,
                    record_video,
                    width,
                    height,
                    audio_pt,
                    video_pt,
                )?;
                while let Some(pkt) = rx.recv().await {
                    muxer.push_rtp_packet(&pkt);
                }

                let frames = muxer.frames_written();
                let _ = muxer.finish();
                if frames == 0 {
                    let _ = tokio::fs::remove_file(&temp_webm).await;
                    return Ok(None);
                }

                let data = tokio::fs::read(&temp_webm).await?;
                let _ = tokio::fs::remove_file(&temp_webm).await;
                let size = data.len() as u64;
                storage
                    .put(&destination_path, Bytes::from(data))
                    .await
                    .map_err(|e| {
                        EgressError::Ffmpeg(format!(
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

        let is_rtmp = format == OutputFormat::Rtmp;
        let nonce = Uuid::new_v4().simple();
        let temp_dir = std::env::temp_dir();
        let (temp_output_path, target_output) = if is_rtmp {
            let url = options.rtmp_url.clone().ok_or_else(|| {
                EgressError::Ffmpeg("RTMP output requires a valid rtmp_url".to_string())
            })?;
            (None, url)
        } else {
            let path = temp_dir.join(format!(
                "alvio_egress_{session_id}_{nonce}.{}",
                format.extension()
            ));
            let s = path.to_string_lossy().into_owned();
            (Some(path), s)
        };

        let slot_count = match options.layout {
            EgressLayout::Single => 1,
            EgressLayout::Grid | EgressLayout::Speaker => options.grid_slots.clamp(1, 9),
        };

        let mut sdp_paths = Vec::with_capacity(slot_count);
        let mut sdp_strs = Vec::with_capacity(slot_count);
        let mut audio_addrs: Vec<Option<SocketAddr>> = Vec::with_capacity(slot_count);
        let mut video_addrs: Vec<Option<SocketAddr>> = Vec::with_capacity(slot_count);
        let mut used_ports: HashSet<u16> = HashSet::new();

        for slot in 0..slot_count {
            let audio_port = if record_audio || !record_video {
                match allocate_unique_udp_port(&mut used_ports) {
                    Ok(p) => p,
                    Err(e) => {
                        cleanup_paths_sync(&sdp_paths);
                        return Err(e);
                    }
                }
            } else {
                0
            };
            let video_port = if record_video {
                match allocate_unique_udp_port(&mut used_ports) {
                    Ok(p) => Some(p),
                    Err(e) => {
                        cleanup_paths_sync(&sdp_paths);
                        return Err(e);
                    }
                }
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
            if let Err(e) = std::fs::write(&sdp_path, generate_rtp_sdp(&sdp_cfg)) {
                cleanup_paths_sync(&sdp_paths);
                return Err(EgressError::Io(e));
            }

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
            FfmpegCommandBuilder::build_rtp_sdp_args(
                &sdp_strs[0],
                format,
                &target_output,
                record_video,
            )
        } else {
            FfmpegCommandBuilder::build_composite_args(
                &sdp_strs,
                options.layout,
                format,
                &target_output,
                record_audio || !record_video,
                record_video,
                options.width,
                options.height,
            )
        };

        let mut supervisor = match FfmpegSupervisor::spawn_with_args(args, format, &target_output) {
            Ok(sup) => sup,
            Err(e) => {
                cleanup_paths_sync(&sdp_paths);
                return Err(e);
            }
        };
        let is_mock = supervisor.is_mock();
        let worker_sdp_paths = sdp_paths.clone();
        let worker_out_path = temp_output_path.clone();
        let audio_pt = options.audio_pt;

        let handle = tokio::spawn(async move {
            let mut packets_sent = 0u64;
            let mut audio_ssrc_slot: HashMap<u32, usize> = HashMap::new();
            let mut video_ssrc_slot: HashMap<u32, usize> = HashMap::new();
            let mut next_audio_slot = 0usize;
            let mut next_video_slot = 0usize;

            if !is_mock {
                match UdpSocket::bind("127.0.0.1:0").await {
                    Ok(sender) => {
                        while let Some(pkt) = rx.recv().await {
                            let is_audio = pkt.header.payload_type == audio_pt || !record_video;
                            let target = if is_audio {
                                let slot = if slot_count == 1 {
                                    0
                                } else if let Some(&s) = audio_ssrc_slot.get(&pkt.header.ssrc) {
                                    s
                                } else if next_audio_slot < slot_count {
                                    let s = next_audio_slot;
                                    next_audio_slot += 1;
                                    audio_ssrc_slot.insert(pkt.header.ssrc, s);
                                    s
                                } else {
                                    continue;
                                };
                                audio_addrs[slot]
                            } else {
                                let slot = if slot_count == 1 {
                                    0
                                } else if let Some(&s) = video_ssrc_slot.get(&pkt.header.ssrc) {
                                    s
                                } else if next_video_slot < slot_count {
                                    let s = next_video_slot;
                                    next_video_slot += 1;
                                    video_ssrc_slot.insert(pkt.header.ssrc, s);
                                    s
                                } else {
                                    continue;
                                };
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
            let mut upload_err: Option<EgressError> = None;

            if !is_mock && !is_rtmp {
                if let Some(ref out_path) = worker_out_path {
                    if tokio::fs::try_exists(out_path).await.unwrap_or(false) {
                        if format == OutputFormat::Hls {
                            let prefix = out_path
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let dest_dir = std::path::Path::new(&destination_path)
                                .parent()
                                .map(|p| p.to_string_lossy().replace('\\', "/"))
                                .unwrap_or_default();
                            if let Some(parent) = out_path.parent() {
                                if let Ok(mut entries) = tokio::fs::read_dir(parent).await {
                                    let mut total = 0u64;
                                    while let Ok(Some(entry)) = entries.next_entry().await {
                                        let name = entry.file_name().to_string_lossy().into_owned();
                                        if name.starts_with(&prefix)
                                            && (name.ends_with(".ts") || name.ends_with(".m3u8"))
                                        {
                                            let path = entry.path();
                                            if let Ok(data) = tokio::fs::read(&path).await {
                                                let rel = if name.ends_with(".m3u8") {
                                                    destination_path.clone()
                                                } else if dest_dir.is_empty() {
                                                    name.clone()
                                                } else {
                                                    format!("{dest_dir}/{name}")
                                                };
                                                total += data.len() as u64;
                                                if let Err(e) =
                                                    storage.put(&rel, Bytes::from(data)).await
                                                {
                                                    upload_err = Some(EgressError::Ffmpeg(
                                                        format!("Failed uploading HLS asset '{rel}': {e}"),
                                                    ));
                                                }
                                            }
                                            let _ = tokio::fs::remove_file(&path).await;
                                        }
                                    }
                                    if total > 0 {
                                        uploaded_bytes = Some(total);
                                    }
                                }
                            }
                        } else {
                            match tokio::fs::read(out_path).await {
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
                                            upload_err = Some(EgressError::Ffmpeg(format!(
                                                "Failed uploading egress output: {e}"
                                            )));
                                        }
                                    }
                                }
                                Ok(_) => {
                                    debug!(session = %session_id, "FFmpeg produced empty output file; skipping upload");
                                }
                                Err(e) => {
                                    upload_err = Some(EgressError::Io(e));
                                }
                            }
                        }
                    }
                    let _ = tokio::fs::remove_file(out_path).await;
                }
            }

            for path in worker_sdp_paths {
                let _ = tokio::fs::remove_file(path).await;
            }

            if let Some(err) = upload_err {
                return Err(err);
            }
            Ok(uploaded_bytes)
        });

        Ok(Self {
            handle,
            is_mock,
            active_engine: EgressEngine::Ffmpeg,
            active_layout: options.layout,
            sdp_paths,
            temp_output_path,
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
                Err(EgressError::Ffmpeg(format!(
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

fn cleanup_paths_sync(paths: &[PathBuf]) {
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
}

fn allocate_unique_udp_port(used: &mut HashSet<u16>) -> EgressResult<u16> {
    for _ in 0..32 {
        let sock = std::net::UdpSocket::bind("127.0.0.1:0")?;
        let port = sock.local_addr()?.port();
        if used.insert(port) {
            return Ok(port);
        }
    }
    Err(EgressError::Ffmpeg(
        "Failed to allocate unique ephemeral UDP port".to_string(),
    ))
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
                OutputFormat::Rtmp,
                EgressLayout::Single
            ),
            EgressEngine::Ffmpeg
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
                rtmp_url: None,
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

        let _ = worker
            .finish()
            .await
            .expect("grid worker should finish cleanly");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
