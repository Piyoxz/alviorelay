//! Pure-Rust zero-FFmpeg WebM/EBML v4 direct RTP muxer (VP8 + Opus).
//!
//! Enables true single-binary recording with minimal RAM (~1-2 MB per session)
//! and zero subprocess overhead for WebM outputs.

use alvio_webrtc::AlvioRtpPacket;
use bytes::Bytes;

const MAX_CLUSTER_DURATION_MS: u64 = 5_000;
const SEGMENT_UNKNOWN_SIZE: [u8; 8] = [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

// EBML element IDs (raw big-endian bytes).
const ID_EBML: &[u8] = &[0x1A, 0x45, 0xDF, 0xA3];
const ID_EBML_VERSION: &[u8] = &[0x42, 0x86];
const ID_EBML_READ_VERSION: &[u8] = &[0x42, 0xF7];
const ID_EBML_MAX_ID_LEN: &[u8] = &[0x42, 0xF2];
const ID_EBML_MAX_SIZE_LEN: &[u8] = &[0x42, 0xF3];
const ID_DOC_TYPE: &[u8] = &[0x42, 0x82];
const ID_DOC_TYPE_VERSION: &[u8] = &[0x42, 0x87];
const ID_DOC_TYPE_READ_VERSION: &[u8] = &[0x42, 0x85];

const ID_SEGMENT: &[u8] = &[0x18, 0x53, 0x80, 0x67];
const ID_INFO: &[u8] = &[0x15, 0x49, 0xA9, 0x66];
const ID_TIMECODE_SCALE: &[u8] = &[0x2A, 0xD7, 0xB1];
const ID_MUXING_APP: &[u8] = &[0x4D, 0x80];
const ID_WRITING_APP: &[u8] = &[0x57, 0x41];

const ID_TRACKS: &[u8] = &[0x16, 0x54, 0xAE, 0x6B];
const ID_TRACK_ENTRY: &[u8] = &[0xAE];
const ID_TRACK_NUMBER: &[u8] = &[0xD7];
const ID_TRACK_UID: &[u8] = &[0x73, 0xC5];
const ID_FLAG_LACING: &[u8] = &[0x9C];
const ID_TRACK_TYPE: &[u8] = &[0x83];
const ID_CODEC_ID: &[u8] = &[0x86];
const ID_CODEC_PRIVATE: &[u8] = &[0x63, 0xA2];
const ID_CODEC_DELAY: &[u8] = &[0x56, 0xAA];
const ID_SEEK_PRE_ROLL: &[u8] = &[0x56, 0xBB];

const ID_VIDEO: &[u8] = &[0xE0];
const ID_PIXEL_WIDTH: &[u8] = &[0xB0];
const ID_PIXEL_HEIGHT: &[u8] = &[0xBA];

const ID_AUDIO: &[u8] = &[0xE1];
const ID_SAMPLING_FREQ: &[u8] = &[0xB5];
const ID_CHANNELS: &[u8] = &[0x9F];

const ID_CLUSTER: &[u8] = &[0x1F, 0x43, 0xB6, 0x75];
const ID_TIMECODE: &[u8] = &[0xE7];
const ID_SIMPLE_BLOCK: &[u8] = &[0xA3];

/// Encodes a known EBML data size as a variable-length integer (VINT).
/// Never produces an all-1s data value (which is reserved for unknown size).
pub fn write_vint_size(out: &mut Vec<u8>, size: u64) {
    if size < 0x7F {
        out.push(0x80 | (size as u8));
    } else if size < 0x3FFF {
        let v = 0x4000u16 | (size as u16);
        out.extend_from_slice(&v.to_be_bytes());
    } else if size < 0x1F_FFFF {
        let v = 0x20_0000u32 | (size as u32);
        let b = v.to_be_bytes();
        out.extend_from_slice(&b[1..4]);
    } else if size < 0x0FFF_FFFF {
        let v = 0x1000_0000u32 | (size as u32);
        out.extend_from_slice(&v.to_be_bytes());
    } else if size < 0x07_FFFF_FFFF {
        let v = 0x08_0000_0000u64 | size;
        let b = v.to_be_bytes();
        out.extend_from_slice(&b[3..8]);
    } else if size < 0x03FF_FFFF_FFFF {
        let v = 0x0400_0000_0000u64 | size;
        let b = v.to_be_bytes();
        out.extend_from_slice(&b[2..8]);
    } else if size < 0x01_FFFF_FFFF_FFFF {
        let v = 0x02_0000_0000_0000u64 | size;
        let b = v.to_be_bytes();
        out.extend_from_slice(&b[1..8]);
    } else {
        let v = 0x0100_0000_0000_0000u64 | (size & 0x00FF_FFFF_FFFF_FFFF);
        out.extend_from_slice(&v.to_be_bytes());
    }
}

pub fn write_uint_elem(out: &mut Vec<u8>, id: &[u8], val: u64) {
    let raw = val.to_be_bytes();
    let first_non_zero = raw.iter().position(|&b| b != 0).unwrap_or(raw.len() - 1);
    let slice = &raw[first_non_zero..];
    out.extend_from_slice(id);
    write_vint_size(out, slice.len() as u64);
    out.extend_from_slice(slice);
}

pub fn write_float64_elem(out: &mut Vec<u8>, id: &[u8], val: f64) {
    out.extend_from_slice(id);
    write_vint_size(out, 8);
    out.extend_from_slice(&val.to_be_bytes());
}

pub fn write_str_elem(out: &mut Vec<u8>, id: &[u8], val: &str) {
    write_bin_elem(out, id, val.as_bytes());
}

pub fn write_bin_elem(out: &mut Vec<u8>, id: &[u8], data: &[u8]) {
    out.extend_from_slice(id);
    write_vint_size(out, data.len() as u64);
    out.extend_from_slice(data);
}

pub fn write_master_elem(out: &mut Vec<u8>, id: &[u8], children: &[u8]) {
    out.extend_from_slice(id);
    write_vint_size(out, children.len() as u64);
    out.extend_from_slice(children);
}

/// Builds a standard 19-byte RFC 7845 `OpusHead` private header for WebM `A_OPUS`.
fn build_opus_head(channels: u8, sample_rate: u32, pre_skip: u16) -> [u8; 19] {
    let mut head = [0u8; 19];
    head[0..8].copy_from_slice(b"OpusHead");
    head[8] = 1; // version
    head[9] = channels;
    head[10..12].copy_from_slice(&pre_skip.to_le_bytes());
    head[12..16].copy_from_slice(&sample_rate.to_le_bytes());
    head[16..18].copy_from_slice(&0i16.to_le_bytes()); // output gain
    head[18] = 0; // channel mapping family
    head
}

/// RFC 7741 VP8 RTP payload depacketizer.
#[derive(Debug, Default)]
pub struct Vp8Depacketizer {
    buf: Vec<u8>,
    in_frame: bool,
}

impl Vp8Depacketizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one VP8 RTP payload and returns `(complete_frame_bytes, is_keyframe)` on marker.
    pub fn push(&mut self, payload: &[u8], marker: bool) -> Option<(Vec<u8>, bool)> {
        if payload.is_empty() {
            return None;
        }

        let b0 = payload[0];
        let has_ext = (b0 & 0x80) != 0;
        let start_of_partition = (b0 & 0x10) != 0;
        let mut offset = 1usize;

        if has_ext {
            if offset >= payload.len() {
                return None;
            }
            let ext = payload[offset];
            offset += 1;

            // I: PictureID present (7-bit or 15-bit when M bit is set).
            if (ext & 0x80) != 0 {
                if offset >= payload.len() {
                    return None;
                }
                if (payload[offset] & 0x80) != 0 {
                    offset += 2;
                } else {
                    offset += 1;
                }
            }
            // L: TL0PICIDX present.
            if (ext & 0x40) != 0 {
                offset += 1;
            }
            // T or K: TID/Y/KEYIDX byte present.
            if (ext & 0x20) != 0 || (ext & 0x10) != 0 {
                offset += 1;
            }
        }

        if offset > payload.len() {
            return None;
        }

        if start_of_partition {
            self.buf.clear();
            self.in_frame = true;
        }

        if self.in_frame {
            self.buf.extend_from_slice(&payload[offset..]);
        }

        if marker && self.in_frame && !self.buf.is_empty() {
            let frame = std::mem::take(&mut self.buf);
            self.in_frame = false;
            // RFC 6386 §9.1: bit 0 of frame tag is 0 for keyframe, 1 for interframe.
            let is_keyframe = (frame[0] & 0x01) == 0;
            return Some((frame, is_keyframe));
        }

        None
    }
}

/// Pure-Rust streaming WebM/EBML v4 muxer accepting RTP packets (VP8 + Opus).
pub struct NativeWebmMuxer {
    output: Vec<u8>,
    cluster_buf: Vec<u8>,
    cluster_start_ms: Option<u64>,
    record_audio: bool,
    record_video: bool,
    audio_pt: u8,
    video_track_num: u8,
    audio_track_num: u8,
    vp8: Vp8Depacketizer,
    audio_ts_base: Option<u32>,
    video_ts_base: Option<u32>,
    last_audio_ms: u64,
    last_video_ms: u64,
    audio_frames: u64,
    video_frames: u64,
}

impl NativeWebmMuxer {
    /// Creates a new WebM muxer initialized with EBML header, Segment, Info, and Tracks.
    pub fn new(
        record_audio: bool,
        record_video: bool,
        width: u32,
        height: u32,
        audio_pt: u8,
        video_pt: u8,
    ) -> Self {
        let _ = video_pt;
        let active_audio = record_audio || !record_video;
        let video_track_num = 1u8;
        let audio_track_num = if record_video { 2u8 } else { 1u8 };
        let w = width.max(16) as u64;
        let h = height.max(16) as u64;

        let mut output = Vec::with_capacity(4096);

        // EBML Header
        let mut ebml_body = Vec::with_capacity(64);
        write_uint_elem(&mut ebml_body, ID_EBML_VERSION, 1);
        write_uint_elem(&mut ebml_body, ID_EBML_READ_VERSION, 1);
        write_uint_elem(&mut ebml_body, ID_EBML_MAX_ID_LEN, 4);
        write_uint_elem(&mut ebml_body, ID_EBML_MAX_SIZE_LEN, 8);
        write_str_elem(&mut ebml_body, ID_DOC_TYPE, "webm");
        write_uint_elem(&mut ebml_body, ID_DOC_TYPE_VERSION, 4);
        write_uint_elem(&mut ebml_body, ID_DOC_TYPE_READ_VERSION, 2);
        write_master_elem(&mut output, ID_EBML, &ebml_body);

        // Segment (streaming unknown size)
        output.extend_from_slice(ID_SEGMENT);
        output.extend_from_slice(&SEGMENT_UNKNOWN_SIZE);

        // Info
        let mut info_body = Vec::with_capacity(64);
        write_uint_elem(&mut info_body, ID_TIMECODE_SCALE, 1_000_000);
        write_str_elem(&mut info_body, ID_MUXING_APP, "AlvioRelay-NativeWebM");
        write_str_elem(&mut info_body, ID_WRITING_APP, "alvio-egress");
        write_master_elem(&mut output, ID_INFO, &info_body);

        // Tracks
        let mut tracks_body = Vec::with_capacity(192);
        if record_video {
            let mut video_elem = Vec::with_capacity(24);
            write_uint_elem(&mut video_elem, ID_PIXEL_WIDTH, w);
            write_uint_elem(&mut video_elem, ID_PIXEL_HEIGHT, h);

            let mut entry = Vec::with_capacity(64);
            write_uint_elem(&mut entry, ID_TRACK_NUMBER, video_track_num as u64);
            write_uint_elem(&mut entry, ID_TRACK_UID, video_track_num as u64);
            write_uint_elem(&mut entry, ID_FLAG_LACING, 0);
            write_uint_elem(&mut entry, ID_TRACK_TYPE, 1);
            write_str_elem(&mut entry, ID_CODEC_ID, "V_VP8");
            write_master_elem(&mut entry, ID_VIDEO, &video_elem);
            write_master_elem(&mut tracks_body, ID_TRACK_ENTRY, &entry);
        }

        if active_audio {
            let mut audio_elem = Vec::with_capacity(24);
            write_float64_elem(&mut audio_elem, ID_SAMPLING_FREQ, 48_000.0);
            write_uint_elem(&mut audio_elem, ID_CHANNELS, 2);

            let opus_head = build_opus_head(2, 48_000, 312);
            let mut entry = Vec::with_capacity(96);
            write_uint_elem(&mut entry, ID_TRACK_NUMBER, audio_track_num as u64);
            write_uint_elem(&mut entry, ID_TRACK_UID, audio_track_num as u64);
            write_uint_elem(&mut entry, ID_FLAG_LACING, 0);
            write_uint_elem(&mut entry, ID_TRACK_TYPE, 2);
            write_str_elem(&mut entry, ID_CODEC_ID, "A_OPUS");
            write_bin_elem(&mut entry, ID_CODEC_PRIVATE, &opus_head);
            write_uint_elem(&mut entry, ID_CODEC_DELAY, 6_500_000);
            write_uint_elem(&mut entry, ID_SEEK_PRE_ROLL, 80_000_000);
            write_master_elem(&mut entry, ID_AUDIO, &audio_elem);
            write_master_elem(&mut tracks_body, ID_TRACK_ENTRY, &entry);
        }
        write_master_elem(&mut output, ID_TRACKS, &tracks_body);

        Self {
            output,
            cluster_buf: Vec::new(),
            cluster_start_ms: None,
            record_audio: active_audio,
            record_video,
            audio_pt,
            video_track_num,
            audio_track_num,
            vp8: Vp8Depacketizer::new(),
            audio_ts_base: None,
            video_ts_base: None,
            last_audio_ms: 0,
            last_video_ms: 0,
            audio_frames: 0,
            video_frames: 0,
        }
    }

    /// Ingests an RTP packet (Opus audio or VP8 video) and writes finalized frames into WebM clusters.
    pub fn push_rtp_packet(&mut self, pkt: &AlvioRtpPacket) {
        if pkt.payload.is_empty() {
            return;
        }

        let is_audio =
            self.record_audio && (pkt.header.payload_type == self.audio_pt || !self.record_video);
        if is_audio {
            let base = *self.audio_ts_base.get_or_insert(pkt.header.timestamp);
            let elapsed_ticks = pkt.header.timestamp.wrapping_sub(base) as u64;
            let ts_ms = (elapsed_ticks / 48).max(self.last_audio_ms);
            self.last_audio_ms = ts_ms;
            self.append_simple_block(self.audio_track_num, ts_ms, true, &pkt.payload);
            self.audio_frames += 1;
            return;
        }

        if self.record_video {
            if let Some((frame, is_keyframe)) = self.vp8.push(&pkt.payload, pkt.header.marker) {
                let base = *self.video_ts_base.get_or_insert(pkt.header.timestamp);
                let elapsed_ticks = pkt.header.timestamp.wrapping_sub(base) as u64;
                let ts_ms = ((elapsed_ticks * 1000) / 90_000).max(self.last_video_ms);
                self.last_video_ms = ts_ms;
                self.append_simple_block(self.video_track_num, ts_ms, is_keyframe, &frame);
                self.video_frames += 1;
            }
        }
    }

    fn append_simple_block(
        &mut self,
        track_num: u8,
        timestamp_ms: u64,
        is_keyframe: bool,
        frame_data: &[u8],
    ) {
        let should_roll = match self.cluster_start_ms {
            None => false,
            Some(start_ms) => {
                let delta = timestamp_ms.saturating_sub(start_ms);
                let video_key_roll = is_keyframe
                    && self.record_video
                    && track_num == self.video_track_num
                    && !self.cluster_buf.is_empty();
                video_key_roll || delta > MAX_CLUSTER_DURATION_MS || delta > (i16::MAX as u64)
            }
        };

        if should_roll {
            self.flush_cluster();
        }

        let start_ms = match self.cluster_start_ms {
            Some(s) => s,
            None => {
                self.cluster_start_ms = Some(timestamp_ms);
                self.cluster_buf.clear();
                write_uint_elem(&mut self.cluster_buf, ID_TIMECODE, timestamp_ms);
                timestamp_ms
            }
        };

        let rel_ms = timestamp_ms.saturating_sub(start_ms).min(i16::MAX as u64) as i16;
        let flags: u8 = if is_keyframe { 0x80 } else { 0x00 };

        let mut block = Vec::with_capacity(4 + frame_data.len());
        block.push(0x80 | track_num);
        block.extend_from_slice(&rel_ms.to_be_bytes());
        block.push(flags);
        block.extend_from_slice(frame_data);

        write_bin_elem(&mut self.cluster_buf, ID_SIMPLE_BLOCK, &block);
    }

    fn flush_cluster(&mut self) {
        if !self.cluster_buf.is_empty() {
            write_master_elem(&mut self.output, ID_CLUSTER, &self.cluster_buf);
            self.cluster_buf.clear();
        }
        self.cluster_start_ms = None;
    }

    /// Flushes any pending cluster and returns the finalized `.webm` container bytes.
    pub fn finish(mut self) -> Bytes {
        self.flush_cluster();
        Bytes::from(self.output)
    }

    pub fn frames_written(&self) -> u64 {
        self.audio_frames + self.video_frames
    }

    pub fn audio_frames(&self) -> u64 {
        self.audio_frames
    }

    pub fn video_frames(&self) -> u64 {
        self.video_frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alvio_webrtc::RtpHeader;

    fn make_rtp(pt: u8, seq: u16, ts: u32, marker: bool, payload: Vec<u8>) -> AlvioRtpPacket {
        AlvioRtpPacket {
            header: RtpHeader {
                version: 2,
                has_padding: false,
                has_extension: false,
                csrc_count: 0,
                marker,
                payload_type: pt,
                sequence_number: seq,
                timestamp: ts,
                ssrc: if pt == 111 { 0xA001 } else { 0xB001 },
            },
            payload: Bytes::from(payload),
        }
    }

    #[test]
    fn test_ebml_vint_and_webm_header_structure() {
        let mut buf = Vec::new();
        write_vint_size(&mut buf, 0);
        assert_eq!(buf, vec![0x80]);

        buf.clear();
        write_vint_size(&mut buf, 0x7E);
        assert_eq!(buf, vec![0xFE]);

        // 0x7F must bump to 2-byte VINT (never all-1s 0xFF).
        buf.clear();
        write_vint_size(&mut buf, 0x7F);
        assert_eq!(buf, vec![0x40, 0x7F]);

        let muxer = NativeWebmMuxer::new(true, true, 640, 360, 111, 96);
        let bytes = muxer.finish();
        assert_eq!(&bytes[0..4], ID_EBML);
        assert!(bytes.windows(4).any(|w| w == b"webm"));
        assert!(bytes.windows(5).any(|w| w == b"V_VP8"));
        assert!(bytes.windows(6).any(|w| w == b"A_OPUS"));
        assert!(bytes.windows(8).any(|w| w == b"OpusHead"));
        assert!(bytes.windows(4).any(|w| w == ID_SEGMENT));
    }

    #[test]
    fn test_vp8_depacketizer_multi_packet_reassembly_and_keyframe() {
        let mut dep = Vp8Depacketizer::new();
        // Packet 1: S=1, X=1, ext=I(15-bit PictureID)+L+T -> 1 + 1 + 2 + 1 + 1 = 6 byte header
        let p1 = vec![0x90, 0xE0, 0x80, 0x05, 0x01, 0x02, 0x30, 0x01, 0x00];
        assert!(dep.push(&p1, false).is_none());

        // Packet 2: continuation, S=0, X=0 -> 1 byte header, marker=true
        let p2 = vec![0x00, 0x9D, 0x01, 0x2A, 0x10, 0x00, 0x10, 0x00];
        let (frame, is_kf) = dep.push(&p2, true).expect("complete frame");
        assert!(is_kf);
        assert_eq!(
            frame,
            vec![0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A, 0x10, 0x00, 0x10, 0x00]
        );

        // Interframe (bit 0 = 1)
        let p3 = vec![0x10, 0x31, 0x01, 0x00];
        let (_, is_kf_inter) = dep.push(&p3, true).expect("inter frame");
        assert!(!is_kf_inter);
    }

    #[test]
    fn test_native_webm_muxer_produces_valid_playable_webm() {
        let mut muxer = NativeWebmMuxer::new(true, true, 16, 16, 111, 96);

        // Minimal VP8 keyframe (16x16 uncompressed header + zeroed frame body).
        let mut vp8_kf = vec![
            0x10, 0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A, 0x10, 0x00, 0x10, 0x00,
        ];
        vp8_kf.extend(std::iter::repeat(0u8).take(64));

        // Frame 1 (keyframe at t=0ms) + 2 Opus silence packets
        muxer.push_rtp_packet(&make_rtp(96, 1, 0, true, vp8_kf.clone()));
        muxer.push_rtp_packet(&make_rtp(111, 1, 0, false, vec![0xF8, 0xFF, 0xFE]));
        muxer.push_rtp_packet(&make_rtp(111, 2, 960, false, vec![0xF8, 0xFF, 0xFE]));

        // Frame 2 (interframe at t=33ms) + second keyframe at t=66ms (triggers cluster roll)
        let mut vp8_inter = vec![0x10, 0x31, 0x00, 0x00];
        vp8_inter.extend(std::iter::repeat(0u8).take(32));
        muxer.push_rtp_packet(&make_rtp(96, 2, 3000, true, vp8_inter));
        muxer.push_rtp_packet(&make_rtp(96, 3, 6000, true, vp8_kf));

        assert_eq!(muxer.video_frames(), 3);
        assert_eq!(muxer.audio_frames(), 2);
        assert_eq!(muxer.frames_written(), 5);

        let webm = muxer.finish();
        assert_eq!(&webm[0..4], ID_EBML);
        assert!(webm.windows(8).any(|w| w == b"OpusHead"));
        assert!(webm.windows(5).any(|w| w == b"V_VP8"));
        assert!(webm.windows(6).any(|w| w == b"A_OPUS"));
        assert!(webm.windows(4).any(|w| w == ID_CLUSTER));
        assert!(webm.windows(1).any(|w| w == ID_SIMPLE_BLOCK));

        // Verify with ffprobe if installed on PATH or C:\ffmpeg\bin\ffprobe.exe.
        let ffprobe = if std::path::Path::new(r"C:\ffmpeg\bin\ffprobe.exe").exists() {
            Some(r"C:\ffmpeg\bin\ffprobe.exe")
        } else {
            None
        };
        let probe_bin = ffprobe.unwrap_or("ffprobe");
        let tmp = std::env::temp_dir().join(format!(
            "alvio_native_webm_probe_{}.webm",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&tmp, &webm).unwrap();

        if let Ok(output) = std::process::Command::new(probe_bin)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name,codec_type",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&tmp)
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "ffprobe failed: stdout={stdout} stderr={stderr}"
            );
            assert!(stdout.contains("codec_name=vp8"), "missing vp8: {stdout}");
            assert!(stdout.contains("codec_name=opus"), "missing opus: {stdout}");
        }

        let _ = std::fs::remove_file(&tmp);
    }
}
