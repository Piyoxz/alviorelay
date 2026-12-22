//! Lock-free inter-node RTP cascade pipe for distributing rooms across cluster nodes without Redis.

use alvio_core::{PeerId, RoomId, TrackId};
use alvio_webrtc::AlvioRtpPacket;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;

/// Framed RTP packet forwarded across a multi-node `RoomPipe`.
#[derive(Debug, Clone)]
pub struct PipePacket {
    pub origin_node: String,
    pub room_id: RoomId,
    pub track_id: TrackId,
    pub publisher_peer_id: PeerId,
    pub packet: AlvioRtpPacket,
}

/// Bounded asynchronous pipe linking an origin room router to a remote cascade node.
pub struct RoomPipe {
    pub target_node: String,
    tx: mpsc::Sender<PipePacket>,
    forwarded: AtomicU64,
    dropped: AtomicU64,
}

impl RoomPipe {
    pub fn new(
        target_node: impl Into<String>,
        capacity: usize,
    ) -> (Self, mpsc::Receiver<PipePacket>) {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        (
            Self {
                target_node: target_node.into(),
                tx,
                forwarded: AtomicU64::new(0),
                dropped: AtomicU64::new(0),
            },
            rx,
        )
    }

    /// Non-blocking enqueue into the cascade pipe; drops under backpressure to protect the hot path.
    pub fn try_forward(&self, pkt: PipePacket) -> bool {
        match self.tx.try_send(pkt) {
            Ok(()) => {
                self.forwarded.fetch_add(1, Ordering::Relaxed);
                true
            }
            Err(_) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    pub fn forwarded_count(&self) -> u64 {
        self.forwarded.load(Ordering::Relaxed)
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alvio_webrtc::RtpHeader;
    use bytes::Bytes;

    #[test]
    fn test_room_pipe_forwarding_and_backpressure_drop() {
        let (pipe, mut rx) = RoomPipe::new("node-tokyo-1", 1);
        let mk = |seq: u16| PipePacket {
            origin_node: "node-sg-1".to_string(),
            room_id: RoomId::from("room-global"),
            track_id: TrackId::from("trk-1"),
            publisher_peer_id: PeerId::from("alice"),
            packet: AlvioRtpPacket {
                header: RtpHeader {
                    version: 2,
                    has_padding: false,
                    has_extension: false,
                    csrc_count: 0,
                    marker: false,
                    payload_type: 96,
                    sequence_number: seq,
                    timestamp: 90_000,
                    ssrc: 1001,
                },
                payload: Bytes::from_static(b"vp8"),
            },
        };

        assert!(pipe.try_forward(mk(1)));
        assert!(!pipe.try_forward(mk(2)));
        assert_eq!(pipe.forwarded_count(), 1);
        assert_eq!(pipe.dropped_count(), 1);

        let received = rx.try_recv().unwrap();
        assert_eq!(received.origin_node, "node-sg-1");
        assert_eq!(received.packet.header.sequence_number, 1);
    }
}
