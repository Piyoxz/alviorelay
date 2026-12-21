//! Localhost UDP RTP-to-FFmpeg bridge using a generated RFC 4566 SDP descriptor.

use crate::error::EgressResult;
use crate::supervisor::{FfmpegCommandBuilder, FfmpegSupervisor, OutputFormat};
use alvio_storage::StorageBackend;
use alvio_webrtc::AlvioRtpPacket;
use bytes::Bytes;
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

/// Isolated background worker forwarding `MediaTap` RTP packets to FFmpeg over loopback UDP.
pub struct LiveEgressWorker {
    handle: JoinHandle<EgressResult<Option<u64>>>,
    is_mock: bool,
    sdp_path: PathBuf,
    temp_output_path: PathBuf,
}

impl LiveEgressWorker {
    /// Allocates ephemeral localhost UDP port(s), writes a temp SDP file, spawns FFmpeg,
    /// and forwards RTP packets until `rx` closes.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        session_id: String,
        format: OutputFormat,
        destination_path: String,
        record_audio: bool,
        record_video: bool,
        mut rx: mpsc::Receiver<AlvioRtpPacket>,
        storage: Arc<dyn StorageBackend>,
    ) -> EgressResult<Self> {
        let nonce = Uuid::new_v4().simple();
        let temp_dir = std::env::temp_dir();
        let sdp_path = temp_dir.join(format!("alvio_egress_{session_id}_{nonce}.sdp"));
        let temp_output_path = temp_dir.join(format!(
            "alvio_egress_{session_id}_{nonce}.{}",
            format.extension()
        ));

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
            audio_pt: 111,
            video_pt: 96,
            video_codec: "VP8".to_string(),
        };
        let sdp_content = generate_rtp_sdp(&sdp_cfg);
        std::fs::write(&sdp_path, sdp_content)?;

        let sdp_str = sdp_path.to_string_lossy().into_owned();
        let out_str = temp_output_path.to_string_lossy().into_owned();
        let args =
            FfmpegCommandBuilder::build_rtp_sdp_args(&sdp_str, format, &out_str, record_video);
        let mut supervisor = FfmpegSupervisor::spawn_with_args(args, format, &out_str)?;
        let is_mock = supervisor.is_mock();

        let worker_sdp_path = sdp_path.clone();
        let worker_out_path = temp_output_path.clone();
        let audio_addr: Option<SocketAddr> = (audio_port > 0).then(|| {
            format!("127.0.0.1:{audio_port}")
                .parse()
                .expect("valid addr")
        });
        let video_addr: Option<SocketAddr> =
            video_port.map(|p| format!("127.0.0.1:{p}").parse().expect("valid addr"));

        let handle = tokio::spawn(async move {
            let mut packets_sent = 0u64;
            if !is_mock {
                match UdpSocket::bind("127.0.0.1:0").await {
                    Ok(sender) => {
                        while let Some(pkt) = rx.recv().await {
                            let target =
                                if pkt.header.payload_type == sdp_cfg.audio_pt || !record_video {
                                    audio_addr
                                } else {
                                    video_addr.or(audio_addr)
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

            let _ = tokio::fs::remove_file(&worker_sdp_path).await;
            let _ = tokio::fs::remove_file(&worker_out_path).await;
            Ok(uploaded_bytes)
        });

        Ok(Self {
            handle,
            is_mock,
            sdp_path,
            temp_output_path,
        })
    }

    /// Awaits worker shutdown, upload completion, and temporary file cleanup.
    pub async fn finish(self) -> EgressResult<Option<u64>> {
        match self.handle.await {
            Ok(res) => res,
            Err(e) => {
                let _ = tokio::fs::remove_file(&self.sdp_path).await;
                let _ = tokio::fs::remove_file(&self.temp_output_path).await;
                Err(crate::error::EgressError::Ffmpeg(format!(
                    "Egress worker task panicked or was cancelled: {e}"
                )))
            }
        }
    }

    pub fn is_mock(&self) -> bool {
        self.is_mock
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
            storage,
        )
        .expect("worker spawn should succeed");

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

        let result = tokio::time::timeout(std::time::Duration::from_secs(6), worker.finish())
            .await
            .expect("worker should finish cleanly without hanging");
        assert!(result.is_ok());
    }
}
