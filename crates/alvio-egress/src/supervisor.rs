use crate::error::{EgressError, EgressResult};
use crate::layout::{build_grid_filter_complex, build_speaker_filter_complex};
use crate::session::EgressLayout;
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use tracing::{debug, error, info, warn};

/// Target container format for media egress recordings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputFormat {
    Mp4,
    WebM,
    Hls,
    Rtmp,
}

impl OutputFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::WebM => "webm",
            Self::Hls => "m3u8",
            Self::Rtmp => "flv",
        }
    }
}

/// Command builder for constructing isolated FFmpeg muxing commands.
pub struct FfmpegCommandBuilder;

impl FfmpegCommandBuilder {
    pub fn build_args(format: OutputFormat, output_path: &str) -> Vec<String> {
        let mut args = vec![
            "-y".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
            "-i".to_string(),
            "pipe:0".to_string(),
        ];

        match format {
            OutputFormat::Mp4 => {
                args.extend([
                    "-c:v".to_string(),
                    "copy".to_string(),
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-movflags".to_string(),
                    "+faststart".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::WebM => {
                args.extend([
                    "-c:v".to_string(),
                    "copy".to_string(),
                    "-c:a".to_string(),
                    "libopus".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::Hls => {
                args.extend([
                    "-c:v".to_string(),
                    "copy".to_string(),
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-f".to_string(),
                    "hls".to_string(),
                    "-hls_time".to_string(),
                    "4".to_string(),
                    "-hls_list_size".to_string(),
                    "0".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::Rtmp => {
                args.extend([
                    "-c:v".to_string(),
                    "libx264".to_string(),
                    "-preset".to_string(),
                    "ultrafast".to_string(),
                    "-tune".to_string(),
                    "zerolatency".to_string(),
                    "-pix_fmt".to_string(),
                    "yuv420p".to_string(),
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-ar".to_string(),
                    "44100".to_string(),
                    "-f".to_string(),
                    "flv".to_string(),
                    output_path.to_string(),
                ]);
            }
        }

        args
    }

    /// Builds FFmpeg CLI args ingesting live localhost UDP RTP packets via a generated SDP file.
    pub fn build_rtp_sdp_args(
        sdp_path: &str,
        format: OutputFormat,
        output_path: &str,
        has_video: bool,
    ) -> Vec<String> {
        let mut args = vec![
            "-y".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
            "-protocol_whitelist".to_string(),
            "file,udp,rtp".to_string(),
            "-fflags".to_string(),
            "+genpts+discardcorrupt".to_string(),
            "-analyzeduration".to_string(),
            "1000000".to_string(),
            "-probesize".to_string(),
            "1000000".to_string(),
            "-i".to_string(),
            sdp_path.to_string(),
        ];

        match format {
            OutputFormat::Mp4 => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                args.extend([
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-movflags".to_string(),
                    "+faststart".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::WebM => {
                if has_video {
                    args.extend(["-c:v".to_string(), "copy".to_string()]);
                }
                args.extend([
                    "-c:a".to_string(),
                    "copy".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::Hls => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                args.extend([
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-f".to_string(),
                    "hls".to_string(),
                    "-hls_time".to_string(),
                    "4".to_string(),
                    "-hls_list_size".to_string(),
                    "0".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::Rtmp => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                args.extend([
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-ar".to_string(),
                    "44100".to_string(),
                    "-f".to_string(),
                    "flv".to_string(),
                    output_path.to_string(),
                ]);
            }
        }

        args
    }

    /// Builds FFmpeg CLI args for multi-participant composited Grid or Speaker recordings.
    #[allow(clippy::too_many_arguments)]
    pub fn build_composite_args(
        sdp_paths: &[String],
        layout: EgressLayout,
        format: OutputFormat,
        output_path: &str,
        has_audio: bool,
        has_video: bool,
        width: u32,
        height: u32,
    ) -> Vec<String> {
        let mut args = vec![
            "-y".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
        ];

        for sdp_path in sdp_paths {
            args.extend([
                "-protocol_whitelist".to_string(),
                "file,udp,rtp".to_string(),
                "-fflags".to_string(),
                "+genpts+discardcorrupt".to_string(),
                "-analyzeduration".to_string(),
                "1000000".to_string(),
                "-probesize".to_string(),
                "1000000".to_string(),
                "-i".to_string(),
                sdp_path.clone(),
            ]);
        }

        let video_inputs = if has_video { sdp_paths.len() } else { 0 };
        let audio_inputs = if has_audio { sdp_paths.len() } else { 0 };
        let filter = match layout {
            EgressLayout::Speaker => {
                build_speaker_filter_complex(video_inputs, audio_inputs, width, height)
            }
            EgressLayout::Grid | EgressLayout::Single => {
                build_grid_filter_complex(video_inputs, audio_inputs, width, height)
            }
        };

        if !filter.is_empty() {
            args.extend(["-filter_complex".to_string(), filter]);
        }
        if has_video {
            args.extend(["-map".to_string(), "[vout]".to_string()]);
        }
        if has_audio {
            args.extend(["-map".to_string(), "[aout]".to_string()]);
        }

        match format {
            OutputFormat::Mp4 => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                if has_audio {
                    args.extend(["-c:a".to_string(), "aac".to_string()]);
                }
                args.extend([
                    "-movflags".to_string(),
                    "+faststart".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::WebM => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libvpx".to_string(),
                        "-deadline".to_string(),
                        "realtime".to_string(),
                        "-cpu-used".to_string(),
                        "8".to_string(),
                    ]);
                }
                if has_audio {
                    args.extend(["-c:a".to_string(), "libopus".to_string()]);
                }
                args.push(output_path.to_string());
            }
            OutputFormat::Hls => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                if has_audio {
                    args.extend(["-c:a".to_string(), "aac".to_string()]);
                }
                args.extend([
                    "-f".to_string(),
                    "hls".to_string(),
                    "-hls_time".to_string(),
                    "4".to_string(),
                    "-hls_list_size".to_string(),
                    "0".to_string(),
                    output_path.to_string(),
                ]);
            }
            OutputFormat::Rtmp => {
                if has_video {
                    args.extend([
                        "-c:v".to_string(),
                        "libx264".to_string(),
                        "-preset".to_string(),
                        "ultrafast".to_string(),
                        "-tune".to_string(),
                        "zerolatency".to_string(),
                        "-pix_fmt".to_string(),
                        "yuv420p".to_string(),
                    ]);
                }
                if has_audio {
                    args.extend([
                        "-c:a".to_string(),
                        "aac".to_string(),
                        "-ar".to_string(),
                        "44100".to_string(),
                    ]);
                }
                args.extend(["-f".to_string(), "flv".to_string(), output_path.to_string()]);
            }
        }

        args
    }
}

/// Process supervisor managing the lifecycle of an isolated FFmpeg recording subprocess.
pub struct FfmpegSupervisor {
    child: Option<Child>,
    format: OutputFormat,
    output_path: String,
    is_mock: bool,
}

impl FfmpegSupervisor {
    /// Spawns an isolated FFmpeg process.
    ///
    /// If FFmpeg is not installed on the system, gracefully falls back to mock mode
    /// to avoid crashing development or lightweight server environments.
    pub fn spawn(format: OutputFormat, output_path: &str) -> EgressResult<Self> {
        let args = FfmpegCommandBuilder::build_args(format, output_path);
        Self::spawn_with_args(args, format, output_path)
    }

    /// Spawns an isolated FFmpeg worker using custom CLI arguments.
    pub fn spawn_with_args(
        args: Vec<String>,
        format: OutputFormat,
        output_path: &str,
    ) -> EgressResult<Self> {
        let spawn_result = Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();

        match spawn_result {
            Ok(mut child) => {
                if let Some(stderr) = child.stderr.take() {
                    let out_label = output_path.to_string();
                    tokio::spawn(async move {
                        use tokio::io::{AsyncBufReadExt, BufReader};
                        let mut lines = BufReader::new(stderr).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            debug!(output = %out_label, ffmpeg = %line, "FFmpeg stderr");
                        }
                    });
                }
                info!(output = %output_path, ?format, "Spawned isolated FFmpeg worker process");
                Ok(Self {
                    child: Some(child),
                    format,
                    output_path: output_path.to_string(),
                    is_mock: false,
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                warn!("FFmpeg binary not found on PATH. Operating in simulated egress mode.");
                Ok(Self {
                    child: None,
                    format,
                    output_path: output_path.to_string(),
                    is_mock: true,
                })
            }
            Err(e) => {
                error!(error = %e, "Failed to spawn FFmpeg supervisor");
                Err(EgressError::Ffmpeg(format!("Failed to spawn FFmpeg: {e}")))
            }
        }
    }

    /// Feeds a chunk of media data into the FFmpeg stdin pipe.
    pub async fn write_data(&mut self, data: &[u8]) -> EgressResult<()> {
        if self.is_mock {
            return Ok(());
        }

        if let Some(ref mut child) = self.child {
            if let Some(ref mut stdin) = child.stdin {
                stdin.write_all(data).await?;
            }
        }
        Ok(())
    }

    /// Closes the input pipe and awaits orderly termination of the FFmpeg subprocess.
    pub async fn stop(&mut self) -> EgressResult<()> {
        if self.is_mock {
            return Ok(());
        }

        if let Some(mut child) = self.child.take() {
            drop(child.stdin.take());

            match child.wait().await {
                Ok(status) => {
                    debug!(?status, "FFmpeg worker process exited successfully");
                    Ok(())
                }
                Err(e) => {
                    error!(error = %e, "FFmpeg process error during termination");
                    Err(EgressError::Ffmpeg(format!("FFmpeg wait error: {e}")))
                }
            }
        } else {
            Ok(())
        }
    }

    /// Gracefully stops FFmpeg by sending `q\n` over stdin and waiting up to 2 seconds
    /// before force-killing so no zombie processes remain on Windows or Unix.
    pub async fn stop_graceful(&mut self) -> EgressResult<()> {
        if self.is_mock {
            return Ok(());
        }

        if let Some(mut child) = self.child.take() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(b"q\n").await;
                let _ = stdin.flush().await;
                drop(stdin);
            }

            match tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await {
                Ok(Ok(status)) => {
                    debug!(?status, "FFmpeg worker process exited gracefully");
                    Ok(())
                }
                Ok(Err(e)) => {
                    error!(error = %e, "FFmpeg process error during termination");
                    Err(EgressError::Ffmpeg(format!("FFmpeg wait error: {e}")))
                }
                Err(_) => {
                    warn!("FFmpeg did not exit within 2s; force-killing subprocess");
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    Ok(())
                }
            }
        } else {
            Ok(())
        }
    }

    pub fn is_mock(&self) -> bool {
        self.is_mock
    }

    pub fn output_path(&self) -> &str {
        &self.output_path
    }

    pub fn format(&self) -> OutputFormat {
        self.format
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ffmpeg_command_builder_mp4() {
        let args = FfmpegCommandBuilder::build_args(OutputFormat::Mp4, "/tmp/out.mp4");
        assert!(args.contains(&"-movflags".to_string()));
        assert!(args.contains(&"+faststart".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/out.mp4");
    }

    #[test]
    fn test_ffmpeg_command_builder_webm() {
        let args = FfmpegCommandBuilder::build_args(OutputFormat::WebM, "/tmp/out.webm");
        assert!(args.contains(&"libopus".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/out.webm");
    }

    #[test]
    fn test_ffmpeg_command_builder_hls() {
        let args = FfmpegCommandBuilder::build_args(OutputFormat::Hls, "/tmp/live.m3u8");
        assert!(args.contains(&"-hls_time".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/live.m3u8");
    }

    #[test]
    fn test_ffmpeg_command_builder_rtp_sdp() {
        let args = FfmpegCommandBuilder::build_rtp_sdp_args(
            "/tmp/room.sdp",
            OutputFormat::Mp4,
            "/tmp/room.mp4",
            true,
        );
        assert!(args.contains(&"-protocol_whitelist".to_string()));
        assert!(args.contains(&"file,udp,rtp".to_string()));
        assert!(args.contains(&"-c:v".to_string()));
        assert!(args.contains(&"libx264".to_string()));
        assert!(args.contains(&"/tmp/room.sdp".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/room.mp4");

        let audio_only = FfmpegCommandBuilder::build_rtp_sdp_args(
            "/tmp/audio.sdp",
            OutputFormat::WebM,
            "/tmp/audio.webm",
            false,
        );
        assert!(!audio_only.contains(&"-c:v".to_string()));
        assert!(audio_only.contains(&"copy".to_string()));
    }

    #[test]
    fn test_ffmpeg_command_builder_composite_grid_and_speaker() {
        let sdps = vec![
            "/tmp/s0.sdp".to_string(),
            "/tmp/s1.sdp".to_string(),
            "/tmp/s2.sdp".to_string(),
            "/tmp/s3.sdp".to_string(),
        ];
        let grid = FfmpegCommandBuilder::build_composite_args(
            &sdps,
            EgressLayout::Grid,
            OutputFormat::Mp4,
            "/tmp/grid.mp4",
            true,
            true,
            1280,
            720,
        );
        assert!(grid.contains(&"-filter_complex".to_string()));
        assert!(grid.iter().any(|a| a.contains("xstack=inputs=4")));
        assert!(grid.contains(&"libx264".to_string()));
        assert!(grid.contains(&"ultrafast".to_string()));
        assert_eq!(grid.last().unwrap(), "/tmp/grid.mp4");

        let speaker = FfmpegCommandBuilder::build_composite_args(
            &sdps,
            EgressLayout::Speaker,
            OutputFormat::WebM,
            "/tmp/speaker.webm",
            true,
            true,
            1280,
            720,
        );
        assert!(speaker.iter().any(|a| a.contains("hstack=inputs=2")));
        assert!(speaker.contains(&"libvpx".to_string()));
        assert!(speaker.contains(&"libopus".to_string()));
        assert_eq!(speaker.last().unwrap(), "/tmp/speaker.webm");
    }
}
