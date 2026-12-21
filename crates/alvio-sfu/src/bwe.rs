//! Bandwidth estimation (BWE) and hysteresis-stabilized adaptive simulcast selection.

use alvio_core::StreamLayer;
use parking_lot::RwLock;
use std::time::{Duration, Instant};

/// Configuration for hysteresis-stabilized adaptive simulcast layer switching.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptiveBweConfig {
    /// Bitrate threshold (bps) separating [`StreamLayer::Low`] and [`StreamLayer::Medium`].
    pub low_threshold_bps: u64,
    /// Bitrate threshold (bps) separating [`StreamLayer::Medium`] and [`StreamLayer::High`].
    pub mid_threshold_bps: u64,
    /// Multiplier required above a threshold before upgrading (prevents oscillation).
    pub upgrade_hysteresis_factor: f32,
    /// Minimum cooldown between consecutive layer upgrades/changes before upgrading again.
    pub upgrade_cooldown: Duration,
    /// Maximum acceptable packet loss ratio (`0.0..=1.0`) to permit upgrading.
    pub max_loss_for_upgrade: f32,
    /// Packet loss ratio at or above which the controller immediately steps down a layer.
    pub downgrade_loss_threshold: f32,
    /// RTT (ms) at or above which the controller immediately steps down a layer.
    pub downgrade_rtt_ms: u32,
}

impl Default for AdaptiveBweConfig {
    fn default() -> Self {
        Self {
            low_threshold_bps: 300_000,
            mid_threshold_bps: 1_000_000,
            upgrade_hysteresis_factor: 1.25,
            upgrade_cooldown: Duration::from_secs(3),
            max_loss_for_upgrade: 0.02,
            downgrade_loss_threshold: 0.05,
            downgrade_rtt_ms: 350,
        }
    }
}

/// Bandwidth and Congestion Controller tracking transport-wide estimates.
pub struct BweController {
    state: RwLock<BweState>,
    adaptive: RwLock<AdaptiveState>,
}

struct AdaptiveState {
    current_layer: StreamLayer,
    last_change: Option<Instant>,
}

/// Latest transport-wide bandwidth, packet loss, and RTT measurements.
#[derive(Debug, Clone)]
pub struct BweState {
    pub available_bitrate_bps: u64,
    pub loss_ratio: f32,
    pub rtt_ms: u32,
}

impl BweController {
    pub const DEFAULT_INITIAL_BITRATE: u64 = 1_500_000; // 1.5 Mbps

    pub fn new(initial_bitrate_bps: u64) -> Self {
        Self {
            state: RwLock::new(BweState {
                available_bitrate_bps: initial_bitrate_bps,
                loss_ratio: 0.0,
                rtt_ms: 0,
            }),
            adaptive: RwLock::new(AdaptiveState {
                current_layer: StreamLayer::High,
                last_change: None,
            }),
        }
    }

    /// Update the estimated bandwidth, loss ratio, and RTT.
    pub fn update_estimate(&self, bitrate_bps: u64, loss_ratio: f32, rtt_ms: u32) {
        let mut state = self.state.write();
        state.available_bitrate_bps = bitrate_bps;
        state.loss_ratio = loss_ratio;
        state.rtt_ms = rtt_ms;
    }

    pub fn current_state(&self) -> BweState {
        self.state.read().clone()
    }

    /// Returns the packet-loss-adjusted effective bitrate estimate in bps.
    pub fn effective_bitrate_bps(&self) -> u64 {
        let state = self.state.read();
        let penalty = 1.0 - state.loss_ratio.clamp(0.0, 0.9) as f64;
        (state.available_bitrate_bps as f64 * penalty).round() as u64
    }

    /// Recommends a stream layer based on available bandwidth thresholds.
    ///
    /// - Below `low_threshold_bps`: `StreamLayer::Low`
    /// - Between `low_threshold_bps` and `mid_threshold_bps`: `StreamLayer::Medium`
    /// - At or above `mid_threshold_bps`: `StreamLayer::High`
    pub fn recommend_layer(&self, low_threshold_bps: u64, mid_threshold_bps: u64) -> StreamLayer {
        let state = self.state.read();
        StreamLayer::for_bitrate(
            state.available_bitrate_bps,
            low_threshold_bps,
            mid_threshold_bps,
        )
    }

    /// Recommends a simulcast layer using hysteresis, cooldown, packet-loss, and RTT guards
    /// to eliminate visual quality flapping while downgrading immediately on congestion.
    pub fn recommend_layer_adaptive(
        &self,
        config: &AdaptiveBweConfig,
        now: Instant,
    ) -> StreamLayer {
        let state = self.state.read().clone();
        let effective = (state.available_bitrate_bps as f64
            * (1.0 - state.loss_ratio.clamp(0.0, 0.9) as f64))
            .round() as u64;

        let mut adaptive = self.adaptive.write();
        let current = adaptive.current_layer;

        // Immediate downgrade on severe packet loss or RTT spike.
        if state.loss_ratio >= config.downgrade_loss_threshold
            || state.rtt_ms >= config.downgrade_rtt_ms
        {
            let next = current.step_down().unwrap_or(StreamLayer::Low);
            if next != current {
                adaptive.current_layer = next;
                adaptive.last_change = Some(now);
            }
            return adaptive.current_layer;
        }

        let target = StreamLayer::for_bitrate(
            effective,
            config.low_threshold_bps,
            config.mid_threshold_bps,
        );

        if target < current {
            adaptive.current_layer = target;
            adaptive.last_change = Some(now);
            return adaptive.current_layer;
        }

        if target > current && state.loss_ratio <= config.max_loss_for_upgrade {
            let cooldown_elapsed = match adaptive.last_change {
                None => true,
                Some(last) => now.saturating_duration_since(last) >= config.upgrade_cooldown,
            };
            if cooldown_elapsed {
                let factor = config.upgrade_hysteresis_factor.max(1.0) as f64;
                let required = match current {
                    StreamLayer::Low => (config.low_threshold_bps as f64 * factor).ceil() as u64,
                    StreamLayer::Medium => (config.mid_threshold_bps as f64 * factor).ceil() as u64,
                    StreamLayer::High => u64::MAX,
                };
                if effective >= required {
                    if let Some(next) = current.step_up() {
                        adaptive.current_layer = next;
                        adaptive.last_change = Some(now);
                    }
                }
            }
        }

        adaptive.current_layer
    }
}

impl Default for BweController {
    fn default() -> Self {
        Self::new(Self::DEFAULT_INITIAL_BITRATE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bwe_recommend_layer() {
        let bwe = BweController::new(2_000_000);

        // At 2 Mbps, with thresholds (300k, 1M), should recommend High
        assert_eq!(bwe.recommend_layer(300_000, 1_000_000), StreamLayer::High);

        // Degrade bandwidth to 800 kbps -> Medium
        bwe.update_estimate(800_000, 0.02, 50);
        assert_eq!(bwe.recommend_layer(300_000, 1_000_000), StreamLayer::Medium);

        // Degrade bandwidth to 200 kbps -> Low
        bwe.update_estimate(200_000, 0.15, 120);
        assert_eq!(bwe.recommend_layer(300_000, 1_000_000), StreamLayer::Low);
    }

    #[test]
    fn test_bwe_adaptive_hysteresis_and_fast_downgrade() {
        let cfg = AdaptiveBweConfig::default();
        let bwe = BweController::new(1_500_000);
        let t0 = Instant::now();

        assert_eq!(bwe.recommend_layer_adaptive(&cfg, t0), StreamLayer::High);

        // Immediate downgrade on loss spike even if bitrate looks high.
        bwe.update_estimate(2_000_000, 0.08, 40);
        assert_eq!(bwe.recommend_layer_adaptive(&cfg, t0), StreamLayer::Medium);

        // Recovering just above 1 Mbps is held back by cooldown and hysteresis (needs >= 1.25 Mbps).
        bwe.update_estimate(1_100_000, 0.0, 30);
        assert_eq!(
            bwe.recommend_layer_adaptive(&cfg, t0 + Duration::from_secs(1)),
            StreamLayer::Medium
        );
        assert_eq!(
            bwe.recommend_layer_adaptive(&cfg, t0 + Duration::from_secs(4)),
            StreamLayer::Medium
        );

        // Above hysteresis threshold after cooldown -> upgrades cleanly to High.
        bwe.update_estimate(1_300_000, 0.0, 30);
        assert_eq!(
            bwe.recommend_layer_adaptive(&cfg, t0 + Duration::from_secs(4)),
            StreamLayer::High
        );

        // Immediate downgrade on RTT spike.
        bwe.update_estimate(2_000_000, 0.0, 400);
        assert_eq!(
            bwe.recommend_layer_adaptive(&cfg, t0 + Duration::from_secs(5)),
            StreamLayer::Medium
        );
    }
}
