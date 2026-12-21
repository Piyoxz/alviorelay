use alvio_core::{PeerId, StreamKind, StreamLayer, TrackId};
use alvio_sfu::{
    parse_rfc6464_audio_level, ActiveSpeakerDetector, AdaptiveBweConfig, BweController,
    ConnectionQuality, DynacastConfig, DynacastController, RtpQualityTracker, RtpRouter,
    StreamConsumer, StreamSource, SubscriptionDecision,
};
use alvio_webrtc::{AlvioRtpPacket, RtpHeader};
use bytes::Bytes;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn make_packet(ssrc: u32, seq: u16, ts: u32) -> AlvioRtpPacket {
    AlvioRtpPacket {
        header: RtpHeader {
            version: 2,
            has_padding: false,
            has_extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 96,
            sequence_number: seq,
            timestamp: ts,
            ssrc,
        },
        payload: Bytes::from_static(b"rtp-frame"),
    }
}

#[test]
fn test_anti_lag_sfu_end_to_end_pipeline() {
    let t0 = Instant::now();
    let detector = ActiveSpeakerDetector::default();

    let alice = PeerId::from("alice");
    let bob = PeerId::from("bob");
    let charlie = PeerId::from("charlie");
    let viewer = PeerId::from("viewer");

    let (voice, dbov) = parse_rfc6464_audio_level(0x80 | 18);
    assert!(voice);
    detector.record_audio_level(&bob, dbov, voice, t0);
    let speakers = detector.active_speakers(t0);
    assert_eq!(speakers[0].peer_id, bob);

    let dynacast = DynacastController::new(DynacastConfig {
        max_active_videos: 2,
        high_layer_slots: 1,
        low_bitrate_threshold_bps: 300_000,
        mid_bitrate_threshold_bps: 1_000_000,
    });
    let plan = dynacast.compute_plan(
        &viewer,
        &[alice.clone(), bob.clone(), charlie.clone()],
        &speakers,
        &[],
        1_800_000,
    );
    assert_eq!(
        plan.decisions[0],
        (
            bob.clone(),
            SubscriptionDecision::Forward(StreamLayer::High)
        )
    );
    assert_eq!(
        plan.decisions[1],
        (
            alice.clone(),
            SubscriptionDecision::Forward(StreamLayer::Medium)
        )
    );
    assert_eq!(plan.decisions[2], (charlie, SubscriptionDecision::Paused));

    // Apply decisions to RtpRouter with zero-alloc hot path & pause/resume.
    let router = RtpRouter::new();
    let source = Arc::new(StreamSource::new(
        TrackId::from("trk-bob"),
        bob.clone(),
        1001,
        StreamKind::Video,
        90_000,
    ));
    router.register_source(source);
    let consumer = Arc::new(StreamConsumer::new(
        "sub-viewer".to_string(),
        viewer.clone(),
        2002,
        1,
        StreamLayer::High,
    ));
    router.add_consumer(1001, consumer);

    let mut out = Vec::with_capacity(4);
    router.route_packet_into(&make_packet(1001, 1, 9000), false, &mut out);
    assert_eq!(out.len(), 1);
    assert!(router.source_has_active_consumers(1001));
    assert_eq!(router.layer_demand(1001).highest(), Some(StreamLayer::High));

    assert!(router.pause_consumer(1001, "sub-viewer"));
    assert!(!router.source_has_active_consumers(1001));
    assert!(!router.layer_demand(1001).any());
    router.route_packet_into(&make_packet(1001, 2, 12000), false, &mut out);
    assert!(out.is_empty());

    assert!(router.resume_consumer(1001, "sub-viewer"));
    let mut targeted = Vec::with_capacity(4);
    router.route_packet_with_targets_into(&make_packet(1001, 3, 15000), false, &mut targeted);
    assert_eq!(targeted.len(), 1);
    assert_eq!(targeted[0].0, viewer);

    // Hysteresis BWE & quality tracker.
    let bwe = BweController::new(1_500_000);
    let bwe_cfg = AdaptiveBweConfig::default();
    assert_eq!(
        bwe.recommend_layer_adaptive(&bwe_cfg, t0),
        StreamLayer::High
    );
    bwe.update_estimate(700_000, 0.01, 35);
    assert_eq!(
        bwe.recommend_layer_adaptive(&bwe_cfg, t0 + Duration::from_millis(200)),
        StreamLayer::Medium
    );

    let mut quality = RtpQualityTracker::new(90_000);
    quality.update_rtt_ms(18);
    quality.on_packet(1, 0, t0);
    quality.on_packet(2, 3000, t0 + Duration::from_millis(33));
    let snap = quality.snapshot();
    assert_eq!(snap.quality, ConnectionQuality::Excellent);
    assert!(snap.mos >= 4.0);
}
