//! Dynacast (Last-N) selective forwarding and publisher simulcast demand aggregation.

use crate::speaker::SpeakerLevel;
use alvio_core::{PeerId, StreamLayer};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Configuration for [`DynacastController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynacastConfig {
    /// Maximum number of remote video streams forwarded concurrently to a subscriber.
    pub max_active_videos: usize,
    /// Number of highest-priority active streams eligible for [`StreamLayer::High`].
    pub high_layer_slots: usize,
    /// Bitrate threshold (bps) below which subscribers are capped to [`StreamLayer::Low`].
    pub low_bitrate_threshold_bps: u64,
    /// Bitrate threshold (bps) below which subscribers are capped to [`StreamLayer::Medium`].
    pub mid_bitrate_threshold_bps: u64,
}

impl Default for DynacastConfig {
    fn default() -> Self {
        Self {
            max_active_videos: 6,
            high_layer_slots: 2,
            low_bitrate_threshold_bps: 300_000,
            mid_bitrate_threshold_bps: 1_000_000,
        }
    }
}

/// Forwarding decision for a single `(subscriber, publisher)` video subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubscriptionDecision {
    /// Forward the specified simulcast layer.
    Forward(StreamLayer),
    /// Pause video forwarding (e.g., outside Last-N active window) to save CPU/bandwidth.
    Paused,
}

/// Computed Last-N subscription plan for a single subscriber.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynacastPlan {
    /// Target subscriber peer.
    pub subscriber: PeerId,
    /// Ordered forwarding decisions for each eligible remote publisher.
    pub decisions: Vec<(PeerId, SubscriptionDecision)>,
}

/// Aggregated simulcast layer demand across all subscribers of a publisher.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerDemand {
    /// At least one subscriber wants [`StreamLayer::Low`].
    pub low: bool,
    /// At least one subscriber wants [`StreamLayer::Medium`].
    pub medium: bool,
    /// At least one subscriber wants [`StreamLayer::High`].
    pub high: bool,
}

impl LayerDemand {
    /// Returns `true` if any simulcast layer currently has active demand.
    pub const fn any(&self) -> bool {
        self.low || self.medium || self.high
    }

    /// Returns the highest demanded simulcast layer, if any.
    pub const fn highest(&self) -> Option<StreamLayer> {
        if self.high {
            Some(StreamLayer::High)
        } else if self.medium {
            Some(StreamLayer::Medium)
        } else if self.low {
            Some(StreamLayer::Low)
        } else {
            None
        }
    }
}

/// Computes anti-lag Last-N subscription plans and publisher layer demand.
pub struct DynacastController {
    config: DynacastConfig,
}

impl DynacastController {
    /// Creates a new controller with the provided configuration.
    pub fn new(config: DynacastConfig) -> Self {
        Self { config }
    }

    /// Computes a prioritized Last-N forwarding plan for `subscriber`.
    ///
    /// Ordering priority:
    /// 1. `pinned` publishers
    /// 2. Currently speaking peers from `active_speakers` (loudest first)
    /// 3. Remaining publishers in `publishers` order
    pub fn compute_plan(
        &self,
        subscriber: &PeerId,
        publishers: &[PeerId],
        active_speakers: &[SpeakerLevel],
        pinned: &[PeerId],
        available_bitrate_bps: u64,
    ) -> DynacastPlan {
        let publisher_set: HashSet<&PeerId> =
            publishers.iter().filter(|p| *p != subscriber).collect();
        let mut seen: HashSet<&PeerId> = HashSet::new();
        let mut ordered: Vec<PeerId> = Vec::with_capacity(publisher_set.len());

        // 1. Pinned publishers first.
        for peer in pinned {
            if publisher_set.contains(peer) && seen.insert(peer) {
                ordered.push(peer.clone());
            }
        }

        // 2. Active speakers (already expected loudest-first, sort defensively).
        let mut speakers: Vec<&SpeakerLevel> = active_speakers
            .iter()
            .filter(|s| s.speaking && publisher_set.contains(&s.peer_id))
            .collect();
        speakers.sort_unstable_by_key(|s| s.level_dbov);
        for speaker in speakers {
            if seen.insert(&speaker.peer_id) {
                ordered.push(speaker.peer_id.clone());
            }
        }

        // 3. Remaining publishers.
        for peer in publishers {
            if peer != subscriber && seen.insert(peer) {
                ordered.push(peer.clone());
            }
        }

        let max_layer = StreamLayer::for_bitrate(
            available_bitrate_bps,
            self.config.low_bitrate_threshold_bps,
            self.config.mid_bitrate_threshold_bps,
        );

        let mut decisions = Vec::with_capacity(ordered.len());
        for (idx, peer_id) in ordered.into_iter().enumerate() {
            if idx >= self.config.max_active_videos {
                decisions.push((peer_id, SubscriptionDecision::Paused));
            } else {
                let slot_cap = if idx < self.config.high_layer_slots {
                    StreamLayer::High
                } else {
                    StreamLayer::Medium
                };
                let layer = slot_cap.min(max_layer);
                decisions.push((peer_id, SubscriptionDecision::Forward(layer)));
            }
        }

        DynacastPlan {
            subscriber: subscriber.clone(),
            decisions,
        }
    }

    /// Aggregates the simulcast layers demanded for `publisher` across all subscriber plans.
    pub fn aggregate_publisher_demand(plans: &[DynacastPlan], publisher: &PeerId) -> LayerDemand {
        let mut demand = LayerDemand::default();
        for plan in plans {
            for (peer, decision) in &plan.decisions {
                if peer == publisher {
                    if let SubscriptionDecision::Forward(layer) = decision {
                        match layer {
                            StreamLayer::Low => demand.low = true,
                            StreamLayer::Medium => demand.medium = true,
                            StreamLayer::High => demand.high = true,
                        }
                    }
                }
            }
        }
        demand
    }

    /// Returns the active [`DynacastConfig`].
    pub const fn config(&self) -> DynacastConfig {
        self.config
    }
}

impl Default for DynacastController {
    fn default() -> Self {
        Self::new(DynacastConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dynacast_priority_last_n_and_demand() {
        let controller = DynacastController::new(DynacastConfig {
            max_active_videos: 3,
            high_layer_slots: 1,
            low_bitrate_threshold_bps: 300_000,
            mid_bitrate_threshold_bps: 1_000_000,
        });

        let sub = PeerId::from("viewer");
        let p1 = PeerId::from("p1");
        let p2 = PeerId::from("p2");
        let p3 = PeerId::from("p3");
        let p4 = PeerId::from("p4");

        let speakers = [SpeakerLevel {
            peer_id: p4.clone(),
            level_dbov: 15,
            speaking: true,
        }];
        let pinned = [p3.clone()];
        let publishers = [sub.clone(), p1.clone(), p2.clone(), p3.clone(), p4.clone()];

        let plan = controller.compute_plan(&sub, &publishers, &speakers, &pinned, 2_000_000);
        // Subscriber must never be forwarded to itself.
        assert_eq!(plan.decisions.len(), 4);
        assert_eq!(
            plan.decisions[0],
            (p3.clone(), SubscriptionDecision::Forward(StreamLayer::High))
        );
        assert_eq!(
            plan.decisions[1],
            (
                p4.clone(),
                SubscriptionDecision::Forward(StreamLayer::Medium)
            )
        );
        assert_eq!(
            plan.decisions[2],
            (
                p1.clone(),
                SubscriptionDecision::Forward(StreamLayer::Medium)
            )
        );
        assert_eq!(
            plan.decisions[3],
            (p2.clone(), SubscriptionDecision::Paused)
        );

        let demand_p3 = DynacastController::aggregate_publisher_demand(&[plan.clone()], &p3);
        assert!(demand_p3.any());
        assert_eq!(demand_p3.highest(), Some(StreamLayer::High));

        let demand_p2 = DynacastController::aggregate_publisher_demand(&[plan], &p2);
        assert!(!demand_p2.any());
        assert_eq!(demand_p2.highest(), None);
    }

    #[test]
    fn test_dynacast_bandwidth_caps_layers() {
        let controller = DynacastController::default();
        let sub = PeerId::from("viewer");
        let p1 = PeerId::from("p1");
        let plan = controller.compute_plan(&sub, &[p1.clone()], &[], &[], 200_000);
        assert_eq!(
            plan.decisions,
            vec![(p1, SubscriptionDecision::Forward(StreamLayer::Low))]
        );
    }
}
