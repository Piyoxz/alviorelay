//! RFC 3550 interarrival jitter tracking, packet loss statistics, and ITU-T E-Model MOS scoring.

use crate::nack::seq_gt;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::Instant;

/// Qualitative connection health tier derived from MOS and packet loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionQuality {
    /// Crisp, imperceptible latency/loss (MOS >= 4.0).
    Excellent,
    /// Good interactive quality (MOS >= 3.5).
    Good,
    /// Noticeable degradation (MOS >= 2.8).
    Fair,
    /// Severe degradation (MOS < 2.8).
    Poor,
    /// Severe packet loss or connectivity effectively lost (>= 50% loss).
    Lost,
}

impl fmt::Display for ConnectionQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Excellent => f.write_str("excellent"),
            Self::Good => f.write_str("good"),
            Self::Fair => f.write_str("fair"),
            Self::Poor => f.write_str("poor"),
            Self::Lost => f.write_str("lost"),
        }
    }
}

/// Aggregated RTP quality telemetry snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualitySnapshot {
    /// Total valid packets received.
    pub packets_received: u64,
    /// Total estimated packets lost from sequence gaps.
    pub packets_lost: u64,
    /// Fraction of lost packets in `0.0..=1.0`.
    pub loss_ratio: f32,
    /// Smoothed RFC 3550 interarrival jitter in milliseconds.
    pub jitter_ms: f32,
    /// Latest round-trip time estimate in milliseconds.
    pub rtt_ms: u32,
    /// Estimated Mean Opinion Score (`1.0..=4.5`).
    pub mos: f32,
    /// Qualitative connection tier.
    pub quality: ConnectionQuality,
}

/// Computes an estimated Mean Opinion Score (`1.0..=4.5`) using a simplified ITU-T G.107 E-Model.
pub fn compute_mos(rtt_ms: u32, jitter_ms: f32, loss_ratio: f32) -> f32 {
    let effective_latency = rtt_ms as f32 * 0.5 + jitter_ms * 2.0 + 10.0;
    let r = if effective_latency < 160.0 {
        93.2 - effective_latency / 40.0
    } else {
        93.2 - (effective_latency - 120.0) / 10.0
    };
    let loss_percent = (loss_ratio.clamp(0.0, 1.0)) * 100.0;
    let r = (r - loss_percent * 2.5).clamp(0.0, 100.0);

    let mos = if r <= 0.0 {
        1.0
    } else {
        1.0 + 0.035 * r + 7.0e-6 * r * (r - 60.0) * (100.0 - r)
    };
    mos.clamp(1.0, 4.5)
}

/// Classifies a [`ConnectionQuality`] tier from MOS and loss ratio.
pub fn classify_quality(mos: f32, loss_ratio: f32) -> ConnectionQuality {
    if loss_ratio >= 0.5 {
        ConnectionQuality::Lost
    } else if mos >= 4.0 && loss_ratio < 0.02 {
        ConnectionQuality::Excellent
    } else if mos >= 3.5 && loss_ratio < 0.05 {
        ConnectionQuality::Good
    } else if mos >= 2.8 && loss_ratio < 0.12 {
        ConnectionQuality::Fair
    } else {
        ConnectionQuality::Poor
    }
}

/// Tracks per-stream RFC 3550 interarrival jitter, sequence gap losses, and RTT.
pub struct RtpQualityTracker {
    clock_rate: u32,
    max_seq: Option<u16>,
    last_arrival: Option<Instant>,
    last_rtp_ts: Option<u32>,
    jitter_ts: f64,
    packets_received: u64,
    packets_lost: u64,
    rtt_ms: u32,
}

impl RtpQualityTracker {
    /// Creates a new quality tracker for an RTP stream with the given clock rate (e.g. `90_000`
    /// for video or `48_000` for Opus audio).
    pub fn new(clock_rate: u32) -> Self {
        Self {
            clock_rate: clock_rate.max(1),
            max_seq: None,
            last_arrival: None,
            last_rtp_ts: None,
            jitter_ts: 0.0,
            packets_received: 0,
            packets_lost: 0,
            rtt_ms: 0,
        }
    }

    /// Updates the latest RTT estimate in milliseconds.
    pub fn update_rtt_ms(&mut self, rtt_ms: u32) {
        self.rtt_ms = rtt_ms;
    }

    /// Records arrival of an RTP packet, updating loss counters and RFC 3550 jitter.
    pub fn on_packet(&mut self, seq: u16, rtp_timestamp: u32, arrival: Instant) {
        self.packets_received += 1;

        match self.max_seq {
            None => self.max_seq = Some(seq),
            Some(max_seq) => {
                if seq_gt(seq, max_seq) {
                    let gap = seq.wrapping_sub(max_seq);
                    if gap > 1 && gap <= 1000 {
                        self.packets_lost += (gap - 1) as u64;
                    }
                    self.max_seq = Some(seq);
                } else if self.packets_lost > 0 && seq != max_seq {
                    // Late reordered packet recovers a previously counted loss.
                    self.packets_lost -= 1;
                }
            }
        }

        if let (Some(prev_arrival), Some(prev_ts)) = (self.last_arrival, self.last_rtp_ts) {
            let arrival_diff_secs = arrival
                .saturating_duration_since(prev_arrival)
                .as_secs_f64();
            let arrival_diff_ts = arrival_diff_secs * self.clock_rate as f64;
            let rtp_diff_ts = rtp_timestamp.wrapping_sub(prev_ts) as i32 as f64;
            let transit_diff = (arrival_diff_ts - rtp_diff_ts).abs();
            // RFC 3550 Section A.8: J = J + (|D| - J) / 16
            self.jitter_ts += (transit_diff - self.jitter_ts) / 16.0;
        }

        self.last_arrival = Some(arrival);
        self.last_rtp_ts = Some(rtp_timestamp);
    }

    /// Returns a point-in-time [`QualitySnapshot`].
    pub fn snapshot(&self) -> QualitySnapshot {
        let total = self.packets_received + self.packets_lost;
        let loss_ratio = if total == 0 {
            0.0
        } else {
            self.packets_lost as f32 / total as f32
        };
        let jitter_ms = (self.jitter_ts / self.clock_rate as f64 * 1000.0) as f32;
        let mos = compute_mos(self.rtt_ms, jitter_ms, loss_ratio);
        let quality = classify_quality(mos, loss_ratio);

        QualitySnapshot {
            packets_received: self.packets_received,
            packets_lost: self.packets_lost,
            loss_ratio,
            jitter_ms,
            rtt_ms: self.rtt_ms,
            mos,
            quality,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_mos_and_quality_classification() {
        let great = compute_mos(20, 2.0, 0.0);
        assert!(great >= 4.0);
        assert_eq!(classify_quality(great, 0.0), ConnectionQuality::Excellent);

        let poor = compute_mos(350, 40.0, 0.15);
        assert!(poor < 2.8);
        assert_eq!(classify_quality(poor, 0.15), ConnectionQuality::Poor);
        assert_eq!(classify_quality(1.0, 0.6), ConnectionQuality::Lost);
    }

    #[test]
    fn test_rtp_quality_tracker_jitter_and_loss() {
        let mut tracker = RtpQualityTracker::new(48_000);
        tracker.update_rtt_ms(25);
        let t0 = Instant::now();

        // Ideal 20ms pacing = 960 samples @ 48 kHz.
        tracker.on_packet(1, 0, t0);
        tracker.on_packet(2, 960, t0 + Duration::from_millis(20));
        // Skip seq 3 (1 lost) and add +15ms arrival spike.
        tracker.on_packet(4, 2880, t0 + Duration::from_millis(55));

        let snap = tracker.snapshot();
        assert_eq!(snap.packets_received, 3);
        assert_eq!(snap.packets_lost, 1);
        assert!(snap.jitter_ms > 0.0);
        assert!((snap.loss_ratio - 0.25).abs() < 0.001);
        assert_eq!(snap.rtt_ms, 25);

        // Late arrival of seq 3 recovers the counted loss.
        tracker.on_packet(3, 1920, t0 + Duration::from_millis(60));
        assert_eq!(tracker.snapshot().packets_lost, 0);
    }
}
