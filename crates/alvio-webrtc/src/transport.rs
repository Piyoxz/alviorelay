use crate::packet::AlvioRtpPacket;
use alvio_core::{AlvioError, AlvioResult};
use bytes::Bytes;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;
use str0m::change::SdpOffer;
use str0m::media::{Direction, MediaKind, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{RtpWrite, SeqNo, Ssrc};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tracing::{debug, info, warn};

pub use str0m::channel::{ChannelId, Reliability};
pub use str0m::media::KeyframeRequestKind;

/// Data packet carried across a WebRTC SCTP DataChannel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlvioDataPacket {
    pub channel_id: ChannelId,
    pub label: String,
    pub binary: bool,
    pub data: Bytes,
}

#[derive(Debug)]
pub enum AlvioTransportOutput {
    /// UDP packet that must be transmitted over the socket to a destination address.
    Transmit {
        destination: SocketAddr,
        contents: Vec<u8>,
    },
    /// An incoming media RTP packet received from the peer.
    Rtp(AlvioRtpPacket),
    /// Peer has completed DTLS and ICE handshake and is connected.
    Connected,
    /// Connection state changed to disconnected.
    Disconnected,
    /// Downstream peer requested an intra keyframe (PLI/FIR).
    KeyframeRequest {
        mid: String,
        kind: str0m::media::KeyframeRequestKind,
    },
    /// Egress Bandwidth estimate update (from TWCC / GCC) in bps.
    EgressBitrateEstimate(u64),
    /// WebRTC DataChannel opened.
    DataChannelOpen {
        channel_id: ChannelId,
        label: String,
    },
    /// Incoming data packet from remote peer on a DataChannel.
    DataChannelData(AlvioDataPacket),
    /// DataChannel closed.
    DataChannelClose { channel_id: ChannelId },
    /// Next deadline when `handle_timeout` should be invoked.
    Timeout(Instant),
}

/// AlvioRelay WebRTC Transport wrapping the Sans-I/O `str0m` engine.
pub struct AlvioTransport {
    rtc: Rtc,
    local_addr: SocketAddr,
    connected: bool,
    channel_labels: std::collections::HashMap<ChannelId, String>,
    last_audio_level: Option<(u32, bool, u8)>,
    send_mids: Vec<(Mid, bool, Option<u32>)>,
}

impl AlvioTransport {
    pub fn new(local_addr: SocketAddr) -> AlvioResult<Self> {
        Self::with_external_ip(local_addr, None)
    }

    /// Creates a new transport bound to `local_addr`, optionally advertising a public
    /// server-reflexive IP address in ICE candidates.
    pub fn with_external_ip(
        local_addr: SocketAddr,
        external_ip: Option<IpAddr>,
    ) -> AlvioResult<Self> {
        let mut rtc = Rtc::builder()
            .set_rtp_mode(true)
            .enable_bwe(Some(str0m::bwe::Bitrate::kbps(1500)))
            .build(Instant::now());

        let host_addr = if local_addr.ip().is_unspecified() {
            let loopback = match local_addr.ip() {
                IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
            };
            SocketAddr::new(loopback, local_addr.port())
        } else {
            local_addr
        };

        let host_candidate = Candidate::host(host_addr, "udp")
            .map_err(|e| AlvioError::Transport(format!("Failed to create host candidate: {e}")))?;
        rtc.add_local_candidate(host_candidate);

        if let Some(ext_ip) = external_ip {
            let ext_addr = SocketAddr::new(ext_ip, local_addr.port());
            let srflx = Candidate::server_reflexive(ext_addr, host_addr, "udp").map_err(|e| {
                AlvioError::Transport(format!(
                    "Failed to create server-reflexive candidate for {ext_addr}: {e}"
                ))
            })?;
            rtc.add_local_candidate(srflx);
        }

        Ok(Self {
            rtc,
            local_addr: host_addr,
            connected: false,
            channel_labels: std::collections::HashMap::new(),
            last_audio_level: None,
            send_mids: Vec::new(),
        })
    }

    /// Adds a trickle ICE candidate parsed from an SDP attribute string.
    ///
    /// Accepts strings with or without a leading `"a="`.
    pub fn add_remote_candidate_sdp(&mut self, candidate_sdp: &str) -> AlvioResult<()> {
        let trimmed = candidate_sdp.trim();
        let normalized = trimmed.strip_prefix("a=").unwrap_or(trimmed);
        let candidate = Candidate::from_sdp_string(normalized).map_err(|e| {
            AlvioError::Transport(format!("Failed to parse ICE candidate '{normalized}': {e}"))
        })?;
        self.rtc.add_remote_candidate(candidate);
        Ok(())
    }

    /// Returns `true` if this transport owns the incoming UDP packet (used for single-port mux).
    pub fn accepts_udp(&self, now: Instant, source: SocketAddr, data: &[u8]) -> bool {
        let Ok(contents) = data.try_into() else {
            return false;
        };
        let receive = Receive {
            proto: Protocol::Udp,
            source,
            destination: self.local_addr,
            contents,
        };
        self.rtc.accepts(&Input::Receive(now, receive))
    }

    /// Writes a forwarded RTP payload onto the negotiated outgoing stream for `ssrc`.
    ///
    /// Returns `true` if the outgoing stream existed and accepted the packet.
    #[allow(clippy::too_many_arguments)]
    pub fn write_rtp(
        &mut self,
        ssrc: u32,
        pt: u8,
        seq: u64,
        timestamp: u32,
        marker: bool,
        now: Instant,
        payload: &[u8],
    ) -> bool {
        let ssrc_val = Ssrc::from(ssrc);
        let mut direct = self.rtc.direct_api();
        let Some(stream) = direct.stream_tx(&ssrc_val) else {
            return false;
        };
        let write = RtpWrite::new(
            Pt::from(pt),
            SeqNo::from(seq),
            timestamp,
            now,
            Arc::<[u8]>::from(payload),
        )
        .marker(marker);
        stream.write_rtp(write);
        true
    }

    /// Returns and clears the most recently observed RFC 6464 audio level `(ssrc, voice, dbov)`.
    pub fn take_audio_level(&mut self) -> Option<(u32, bool, u8)> {
        self.last_audio_level.take()
    }

    /// Declares or reuses a negotiated outgoing `StreamTx` matching `is_audio` so forwarded
    /// RTP packets can be encrypted and transmitted to this peer.
    ///
    /// Returns the assigned SSRC if a matching send-capable media line is available.
    pub fn ensure_tx_stream(&mut self, is_audio: bool, preferred_ssrc: u32) -> Option<u32> {
        if let Some((_, _, Some(existing))) = self
            .send_mids
            .iter()
            .find(|(_, audio, assigned)| *audio == is_audio && assigned.is_some())
        {
            return Some(*existing);
        }
        let slot = self
            .send_mids
            .iter_mut()
            .find(|(_, audio, assigned)| *audio == is_audio && assigned.is_none())?;
        let mid = slot.0;
        let actual_ssrc = {
            let mut direct = self.rtc.direct_api();
            if let Some(existing) = direct.stream_tx_by_mid(mid, None) {
                *existing.ssrc()
            } else {
                direct.declare_stream_tx(Ssrc::from(preferred_ssrc), None, mid, None);
                preferred_ssrc
            }
        };
        slot.2 = Some(actual_ssrc);
        Some(actual_ssrc)
    }

    /// Returns `true` if this transport has at least one negotiated send-capable media line.
    pub fn has_send_media(&self, is_audio: bool) -> bool {
        self.send_mids
            .iter()
            .any(|(_, audio, _)| *audio == is_audio)
    }

    /// Returns `true` while the underlying `str0m` state machine has not been disconnected.
    pub fn is_alive(&self) -> bool {
        self.rtc.is_alive()
    }

    /// Initiates graceful disconnect of the WebRTC transport.
    pub fn disconnect(&mut self) {
        self.connected = false;
        self.rtc.disconnect();
    }

    /// Accepts an incoming SDP Offer string from a remote peer and returns an SDP Answer.
    pub fn accept_remote_offer(&mut self, sdp: &str) -> AlvioResult<String> {
        let offer = SdpOffer::from_sdp_string(sdp)
            .map_err(|e| AlvioError::Transport(format!("Failed to parse remote SDP offer: {e}")))?;

        let answer = self
            .rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|e| AlvioError::Transport(format!("Failed to accept SDP offer: {e}")))?;

        let answer_sdp = answer.to_sdp_string();
        info!(
            "Accepted remote SDP offer, generated SDP answer (len={})",
            answer_sdp.len()
        );
        Ok(answer_sdp)
    }

    /// Creates an outgoing DataChannel with the given label and reliability configuration.
    pub fn create_data_channel(
        &mut self,
        label: &str,
        ordered: bool,
        max_retransmits: Option<u16>,
    ) -> ChannelId {
        let reliability = if let Some(n) = max_retransmits {
            Reliability::MaxRetransmits { retransmits: n }
        } else {
            Reliability::Reliable
        };

        let config = str0m::channel::ChannelConfig {
            label: label.to_string(),
            ordered,
            reliability,
            ..Default::default()
        };

        let id = self.rtc.direct_api().create_data_channel(config);
        self.channel_labels.insert(id, label.to_string());
        id
    }

    /// Transmits data on an active DataChannel.
    pub fn send_data_channel(
        &mut self,
        channel_id: ChannelId,
        binary: bool,
        data: &[u8],
    ) -> AlvioResult<bool> {
        if let Some(mut chan) = self.rtc.channel(channel_id) {
            chan.write(binary, data)
                .map_err(|e| AlvioError::Transport(format!("Failed to write to DataChannel: {e}")))
        } else {
            Ok(false)
        }
    }

    /// Looks up an open or declared DataChannel identifier by its label.
    pub fn channel_id_by_label(&self, label: &str) -> Option<ChannelId> {
        self.channel_labels
            .iter()
            .find(|(_, l)| l.as_str() == label)
            .map(|(id, _)| *id)
    }

    /// Transmits data on the first DataChannel matching `label`.
    pub fn send_data_by_label(
        &mut self,
        label: &str,
        binary: bool,
        data: &[u8],
    ) -> AlvioResult<bool> {
        let Some(channel_id) = self.channel_id_by_label(label) else {
            return Ok(false);
        };
        self.send_data_channel(channel_id, binary, data)
    }

    /// Feed an incoming UDP packet into the Sans-I/O WebRTC state machine.
    pub fn handle_input(
        &mut self,
        now: Instant,
        source: SocketAddr,
        data: &[u8],
    ) -> AlvioResult<()> {
        let receive = Receive {
            proto: Protocol::Udp,
            source,
            destination: self.local_addr,
            contents: data.try_into().map_err(|_| {
                AlvioError::Transport("UDP packet exceeds max MTU size".to_string())
            })?,
        };

        self.rtc
            .handle_input(Input::Receive(now, receive))
            .map_err(|e| AlvioError::Transport(format!("WebRTC handle_input error: {e}")))?;

        Ok(())
    }

    /// Advance internal engine time to deadline.
    pub fn handle_timeout(&mut self, now: Instant) -> AlvioResult<()> {
        self.rtc
            .handle_input(Input::Timeout(now))
            .map_err(|e| AlvioError::Transport(format!("WebRTC handle_timeout error: {e}")))?;
        Ok(())
    }

    /// Polls for the next output from the Sans-I/O state machine.
    pub fn poll_output(&mut self) -> AlvioResult<Option<AlvioTransportOutput>> {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(t)) => {
                    return Ok(Some(AlvioTransportOutput::Transmit {
                        destination: t.destination,
                        contents: t.contents.to_vec(),
                    }));
                }
                Ok(Output::Timeout(t)) => {
                    return Ok(Some(AlvioTransportOutput::Timeout(t)));
                }
                Ok(Output::Event(event)) => match event {
                    Event::Connected => {
                        self.connected = true;
                        info!("WebRTC Transport DTLS-SRTP handshake completed (Connected)");
                        return Ok(Some(AlvioTransportOutput::Connected));
                    }
                    Event::IceConnectionStateChange(state) => {
                        debug!("ICE connection state changed: {:?}", state);
                        if state.is_disconnected() {
                            self.connected = false;
                            return Ok(Some(AlvioTransportOutput::Disconnected));
                        }
                        continue;
                    }
                    Event::KeyframeRequest(req) => {
                        debug!(mid = %req.mid, kind = ?req.kind, "Received downstream KeyframeRequest");
                        return Ok(Some(AlvioTransportOutput::KeyframeRequest {
                            mid: req.mid.to_string(),
                            kind: req.kind,
                        }));
                    }
                    Event::EgressBitrateEstimate(bwe) => {
                        let bps = match bwe {
                            str0m::bwe::BweKind::Twcc(rate) => rate.as_u64(),
                            str0m::bwe::BweKind::Remb(_, rate) => rate.as_u64(),
                            _ => 0,
                        };
                        debug!(bitrate_bps = bps, "Received EgressBitrateEstimate");
                        return Ok(Some(AlvioTransportOutput::EgressBitrateEstimate(bps)));
                    }
                    Event::ChannelOpen(id, label) => {
                        debug!(?id, %label, "WebRTC DataChannel opened");
                        self.channel_labels.insert(id, label.clone());
                        return Ok(Some(AlvioTransportOutput::DataChannelOpen {
                            channel_id: id,
                            label,
                        }));
                    }
                    Event::ChannelData(data) => {
                        let label = self
                            .channel_labels
                            .get(&data.id)
                            .cloned()
                            .unwrap_or_default();
                        let packet = AlvioDataPacket {
                            channel_id: data.id,
                            label,
                            binary: data.binary,
                            data: Bytes::from(data.data),
                        };
                        return Ok(Some(AlvioTransportOutput::DataChannelData(packet)));
                    }
                    Event::ChannelClose(id) => {
                        debug!(?id, "WebRTC DataChannel closed");
                        self.channel_labels.remove(&id);
                        return Ok(Some(AlvioTransportOutput::DataChannelClose {
                            channel_id: id,
                        }));
                    }
                    Event::MediaAdded(media) => {
                        if matches!(media.direction, Direction::SendOnly | Direction::SendRecv) {
                            let is_audio = media.kind == MediaKind::Audio;
                            if !self.send_mids.iter().any(|(m, _, _)| *m == media.mid) {
                                self.send_mids.push((media.mid, is_audio, None));
                            }
                        }
                        continue;
                    }
                    Event::Closed => {
                        self.connected = false;
                        return Ok(Some(AlvioTransportOutput::Disconnected));
                    }
                    Event::RtpPacket(rtp) => {
                        if let Some(level) = rtp.header.ext_vals.audio_level {
                            let dbov = level.saturating_neg().clamp(0, 127) as u8;
                            let voice = rtp.header.ext_vals.voice_activity.unwrap_or(dbov <= 42);
                            self.last_audio_level = Some((*rtp.header.ssrc, voice, dbov));
                        }
                        let packet = AlvioRtpPacket {
                            header: crate::packet::RtpHeader {
                                version: rtp.header.version,
                                has_padding: false,
                                has_extension: false,
                                csrc_count: 0,
                                marker: rtp.header.marker,
                                payload_type: *rtp.header.payload_type,
                                sequence_number: rtp.header.sequence_number,
                                timestamp: rtp.header.timestamp,
                                ssrc: *rtp.header.ssrc,
                            },
                            payload: Bytes::copy_from_slice(&rtp.payload),
                        };
                        return Ok(Some(AlvioTransportOutput::Rtp(packet)));
                    }
                    _ => continue,
                },
                Err(e) => {
                    warn!("WebRTC poll_output error: {:?}", e);
                    return Err(AlvioError::Transport(format!(
                        "WebRTC poll_output error: {e}"
                    )));
                }
            }
        }
    }

    /// Dispatches a keyframe request (PLI or FIR) upstream to the publisher of the given SSRC.
    pub fn request_keyframe(&mut self, ssrc: u32, kind: str0m::media::KeyframeRequestKind) -> bool {
        let ssrc_val = str0m::rtp::Ssrc::from(ssrc);
        if let Some(stream) = self.rtc.direct_api().stream_rx(&ssrc_val) {
            stream.request_keyframe(kind);
            true
        } else {
            false
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_with_external_ip_accepts_host_and_srflx() {
        let local: SocketAddr = "127.0.0.1:7882".parse().unwrap();
        let ext: IpAddr = "203.0.113.10".parse().unwrap();
        let transport = AlvioTransport::with_external_ip(local, Some(ext)).unwrap();
        assert_eq!(transport.local_addr(), local);
        assert!(transport.is_alive());
        assert!(!transport.is_connected());

        let any_addr: SocketAddr = "0.0.0.0:7882".parse().unwrap();
        let transport_any = AlvioTransport::with_external_ip(any_addr, None).unwrap();
        assert_eq!(
            transport_any.local_addr(),
            "127.0.0.1:7882".parse::<SocketAddr>().unwrap()
        );
    }

    #[test]
    fn test_add_remote_candidate_sdp() {
        let local: SocketAddr = "127.0.0.1:7882".parse().unwrap();
        let mut transport = AlvioTransport::new(local).unwrap();

        let cand = "candidate:1 1 udp 2130706431 192.0.2.42 54321 typ host";
        transport.add_remote_candidate_sdp(cand).unwrap();
        transport
            .add_remote_candidate_sdp(&format!("a={cand}"))
            .unwrap();
        assert!(transport
            .add_remote_candidate_sdp("not-a-candidate")
            .is_err());
    }

    #[test]
    fn test_accepts_udp_rejects_unrelated_packet() {
        let local: SocketAddr = "127.0.0.1:7882".parse().unwrap();
        let remote: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        let mut transport = AlvioTransport::new(local).unwrap();
        assert!(!transport.accepts_udp(Instant::now(), remote, b"hello"));
        transport.disconnect();
        assert!(!transport.is_alive());
    }

    #[test]
    fn test_channel_id_by_label_after_create() {
        let local: SocketAddr = "127.0.0.1:7882".parse().unwrap();
        let mut transport = AlvioTransport::new(local).unwrap();
        let id = transport.create_data_channel("chat", true, None);
        assert_eq!(transport.channel_id_by_label("chat"), Some(id));
        assert_eq!(transport.channel_id_by_label("missing"), None);
    }
}
