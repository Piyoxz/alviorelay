use alvio_core::{PeerId, RoomId};
use alvio_relay::SfuMediaEngine;
use alvio_signal::MediaBridge;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::media::{Direction, MediaKind, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{RtpWrite, SeqNo, Ssrc};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;

struct TestPeer {
    rtc: Rtc,
    socket: UdpSocket,
    local_addr: SocketAddr,
    mid: Mid,
    connected: bool,
    rtp_received: usize,
}

impl TestPeer {
    async fn new_with_direction(
        dir: Direction,
    ) -> (
        Self,
        str0m::change::SdpOffer,
        str0m::change::SdpPendingOffer,
    ) {
        let socket = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("bind client udp");
        let local_addr = socket.local_addr().expect("client local addr");

        let mut rtc = Rtc::builder().set_rtp_mode(true).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local_addr, "udp").expect("host candidate"));

        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Audio, dir, None, None, None);
        let (offer, pending) = change.apply().expect("sdp offer");

        (
            Self {
                rtc,
                socket,
                local_addr,
                mid,
                connected: false,
                rtp_received: 0,
            },
            offer,
            pending,
        )
    }

    async fn drain_outputs(&mut self) {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(t)) => {
                    let _ = self.socket.send_to(&t.contents, t.destination).await;
                }
                Ok(Output::Event(Event::Connected)) => {
                    self.connected = true;
                }
                Ok(Output::Event(Event::RtpPacket(_))) => {
                    self.rtp_received += 1;
                }
                Ok(Output::Timeout(_)) | Err(_) => break,
                Ok(Output::Event(_)) => {}
            }
        }
    }

    async fn pump(&mut self, buf: &mut [u8]) {
        let now = Instant::now();
        let _ = self.rtc.handle_input(Input::Timeout(now));
        self.drain_outputs().await;

        loop {
            match self.socket.try_recv_from(buf) {
                Ok((len, src)) => {
                    if let Ok(contents) = (&buf[..len]).try_into() {
                        let receive = Receive {
                            proto: Protocol::Udp,
                            source: src,
                            destination: self.local_addr,
                            contents,
                        };
                        let _ = self
                            .rtc
                            .handle_input(Input::Receive(Instant::now(), receive));
                        self.drain_outputs().await;
                    }
                }
                Err(_) => break,
            }
        }
    }
}

#[tokio::test]
async fn test_sfu_media_engine_live_udp_handshake_and_relay() {
    let bind_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let engine = SfuMediaEngine::bind(bind_addr, None)
        .await
        .expect("bind SFU engine");
    let media_handle = engine.spawn_media_loop();

    let room_id = RoomId::from("live-udp-room");
    let pub_id = PeerId::from("publisher-1");
    let sub_id = PeerId::from("subscriber-1");

    // 1. Publisher connects via real UDP ICE + DTLS-SRTP handshake.
    let (mut publisher, pub_offer, pub_pending) =
        TestPeer::new_with_direction(Direction::SendOnly).await;
    let pub_answer_sdp = engine
        .on_offer(&room_id, &pub_id, &pub_offer.to_sdp_string())
        .expect("SFU offer accept")
        .expect("SFU SDP answer");
    let pub_answer = SdpAnswer::from_sdp_string(&pub_answer_sdp).expect("parse answer");
    publisher
        .rtc
        .sdp_api()
        .accept_answer(pub_pending, pub_answer)
        .expect("accept answer");

    let mut buf = [0u8; 2048];
    let deadline = Instant::now() + Duration::from_secs(5);
    while !publisher.connected && Instant::now() < deadline {
        publisher.pump(&mut buf).await;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        publisher.connected,
        "publisher failed to complete DTLS-SRTP handshake"
    );
    assert_eq!(engine.stats().active_peers, 1);

    // 2. Subscriber connects (RecvOnly) so the SFU forwards encrypted SRTP packets.
    let (mut subscriber, sub_offer, sub_pending) =
        TestPeer::new_with_direction(Direction::RecvOnly).await;
    let sub_answer_sdp = engine
        .on_offer(&room_id, &sub_id, &sub_offer.to_sdp_string())
        .expect("SFU subscriber offer accept")
        .expect("SFU subscriber SDP answer");
    let sub_answer = SdpAnswer::from_sdp_string(&sub_answer_sdp).expect("parse sub answer");
    subscriber
        .rtc
        .sdp_api()
        .accept_answer(sub_pending, sub_answer)
        .expect("accept sub answer");

    let sub_deadline = Instant::now() + Duration::from_secs(5);
    while !subscriber.connected && Instant::now() < sub_deadline {
        publisher.pump(&mut buf).await;
        subscriber.pump(&mut buf).await;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        subscriber.connected,
        "subscriber failed to complete DTLS-SRTP handshake"
    );
    assert_eq!(engine.stats().active_peers, 2);

    // 3. Publisher sends real Opus-shaped RTP packets through the SFU.
    let pub_ssrc = {
        let mut direct = publisher.rtc.direct_api();
        if let Some(existing) = direct.stream_tx_by_mid(publisher.mid, None) {
            existing.ssrc()
        } else {
            let fallback = Ssrc::from(0x1122_3344);
            direct.declare_stream_tx(fallback, None, publisher.mid, None);
            fallback
        }
    };

    let baseline_in = engine.stats().packets_in;
    let baseline_out = engine.stats().packets_out;

    let payload: Arc<[u8]> = Arc::from([0xF8u8, 0xFF, 0xFE, 0x01, 0x02, 0x03]);
    let send_deadline = Instant::now() + Duration::from_secs(5);
    let mut seq = 1u64;
    let mut ts = 0u32;

    while (engine.stats().packets_in <= baseline_in
        || engine.stats().packets_out <= baseline_out
        || subscriber.rtp_received == 0)
        && Instant::now() < send_deadline
    {
        if let Some(stream) = publisher.rtc.direct_api().stream_tx(&pub_ssrc) {
            stream.write_rtp(RtpWrite::new(
                Pt::from(111u8),
                SeqNo::from(seq),
                ts,
                Instant::now(),
                Arc::clone(&payload),
            ));
            seq += 1;
            ts = ts.wrapping_add(960);
        }
        publisher.pump(&mut buf).await;
        subscriber.pump(&mut buf).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let stats = engine.stats();
    assert!(
        stats.packets_in > baseline_in,
        "expected SFU packets_in to increase, got {} (baseline {})",
        stats.packets_in,
        baseline_in
    );
    assert!(
        stats.packets_out > baseline_out,
        "expected SFU packets_out to increase, got {} (baseline {})",
        stats.packets_out,
        baseline_out
    );
    assert!(
        subscriber.rtp_received > 0,
        "expected subscriber to receive decrypted SRTP packets"
    );

    // 4. Verify cleanup on peer leave.
    engine.on_peer_left(&room_id, &pub_id);
    engine.on_peer_left(&room_id, &sub_id);
    let cleaned = engine.stats();
    assert_eq!(cleaned.active_peers, 0);
    assert_eq!(cleaned.active_rooms, 0);

    media_handle.abort();
}
