//! RFC 6464 client-to-mixer audio level parsing and active speaker detection.

use alvio_core::PeerId;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Parses a single RFC 6464 RTP header extension byte into `(voice_activity, dbov)`.
///
/// Bit 7 is the voice activity flag (`1` = voice present), and bits `0..=6` contain the
/// audio level in `-dBov` (`0` = loudest, `127` = digital silence).
#[inline]
pub fn parse_rfc6464_audio_level(ext_byte: u8) -> (bool, u8) {
    let voice = (ext_byte & 0x80) != 0;
    let dbov = ext_byte & 0x7F;
    (voice, dbov)
}

/// Tuning parameters for [`ActiveSpeakerDetector`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeakerConfig {
    /// Maximum smoothed `dBov` level considered speaking (`0` = loudest, `127` = silent).
    pub speaking_threshold_dbov: u8,
    /// Exponential moving average smoothing factor in `(0.0, 1.0]`.
    pub smoothing_alpha: f32,
    /// Duration to keep a peer marked as speaking after their last loud packet.
    pub hangover: Duration,
    /// Duration after which an inactive peer is considered expired and eligible for purge.
    pub expiry: Duration,
}

impl Default for SpeakerConfig {
    fn default() -> Self {
        Self {
            speaking_threshold_dbov: 42,
            smoothing_alpha: 0.35,
            hangover: Duration::from_millis(300),
            expiry: Duration::from_secs(2),
        }
    }
}

/// Snapshot of a peer's smoothed audio level and speaking state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakerLevel {
    /// Identifier of the remote peer.
    pub peer_id: PeerId,
    /// Smoothed RFC 6464 level in `-dBov` (`0` = loudest, `127` = silent).
    pub level_dbov: u8,
    /// Whether the peer is currently classified as actively speaking.
    pub speaking: bool,
}

struct SpeakerState {
    smoothed_dbov: f32,
    last_voice_at: Option<Instant>,
    last_seen_at: Instant,
}

/// Concurrent RFC 6464 active speaker detector used for speaker-aware UIs and Dynacast.
pub struct ActiveSpeakerDetector {
    config: SpeakerConfig,
    peers: DashMap<PeerId, SpeakerState>,
}

impl ActiveSpeakerDetector {
    /// Creates a new detector with the supplied configuration.
    pub fn new(config: SpeakerConfig) -> Self {
        Self {
            config,
            peers: DashMap::new(),
        }
    }

    /// Records a newly observed RFC 6464 audio level sample for `peer_id`.
    pub fn record_audio_level(&self, peer_id: &PeerId, dbov: u8, voice: bool, now: Instant) {
        let clamped_dbov = dbov.min(127) as f32;
        let alpha = self.config.smoothing_alpha.clamp(0.01, 1.0);

        let mut entry = self.peers.entry(peer_id.clone()).or_insert(SpeakerState {
            smoothed_dbov: clamped_dbov,
            last_voice_at: None,
            last_seen_at: now,
        });

        entry.smoothed_dbov = alpha * clamped_dbov + (1.0 - alpha) * entry.smoothed_dbov;
        entry.last_seen_at = now;

        let is_loud = voice && entry.smoothed_dbov <= self.config.speaking_threshold_dbov as f32;
        if is_loud {
            entry.last_voice_at = Some(now);
        }
    }

    /// Returns all currently active speakers sorted loudest-first (lowest `level_dbov` first).
    pub fn active_speakers(&self, now: Instant) -> Vec<SpeakerLevel> {
        let mut active = Vec::new();
        for entry in self.peers.iter() {
            let state = entry.value();
            if now.saturating_duration_since(state.last_seen_at) > self.config.expiry {
                continue;
            }
            if self.state_is_speaking(state, now) {
                active.push(SpeakerLevel {
                    peer_id: entry.key().clone(),
                    level_dbov: state.smoothed_dbov.round().clamp(0.0, 127.0) as u8,
                    speaking: true,
                });
            }
        }
        active.sort_unstable_by_key(|s| s.level_dbov);
        active
    }

    /// Returns the single loudest currently speaking peer, if any.
    pub fn dominant_speaker(&self, now: Instant) -> Option<PeerId> {
        self.active_speakers(now)
            .into_iter()
            .next()
            .map(|s| s.peer_id)
    }

    /// Returns `true` if `peer_id` is currently speaking (including hangover window).
    pub fn is_speaking(&self, peer_id: &PeerId, now: Instant) -> bool {
        self.peers.get(peer_id).is_some_and(|entry| {
            let state = entry.value();
            now.saturating_duration_since(state.last_seen_at) <= self.config.expiry
                && self.state_is_speaking(state, now)
        })
    }

    /// Removes a peer from tracking.
    pub fn remove_peer(&self, peer_id: &PeerId) {
        self.peers.remove(peer_id);
    }

    /// Purges peers whose last sample is older than `expiry`, returning the count removed.
    pub fn purge_expired(&self, now: Instant) -> usize {
        let mut purged = 0usize;
        self.peers.retain(|_, state| {
            if now.saturating_duration_since(state.last_seen_at) > self.config.expiry {
                purged += 1;
                false
            } else {
                true
            }
        });
        purged
    }

    fn state_is_speaking(&self, state: &SpeakerState, now: Instant) -> bool {
        match state.last_voice_at {
            Some(last) => now.saturating_duration_since(last) <= self.config.hangover,
            None => false,
        }
    }
}

impl Default for ActiveSpeakerDetector {
    fn default() -> Self {
        Self::new(SpeakerConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_rfc6464_audio_level() {
        assert_eq!(parse_rfc6464_audio_level(0b1001_0100), (true, 20));
        assert_eq!(parse_rfc6464_audio_level(0b0111_1111), (false, 127));
    }

    #[test]
    fn test_active_speaker_ranking_hangover_and_expiry() {
        let detector = ActiveSpeakerDetector::default();
        let alice = PeerId::from("alice");
        let bob = PeerId::from("bob");
        let charlie = PeerId::from("charlie");
        let t0 = Instant::now();

        detector.record_audio_level(&alice, 30, true, t0);
        detector.record_audio_level(&bob, 14, true, t0);
        detector.record_audio_level(&charlie, 90, false, t0);

        let speakers = detector.active_speakers(t0);
        assert_eq!(speakers.len(), 2);
        assert_eq!(speakers[0].peer_id, bob);
        assert_eq!(speakers[1].peer_id, alice);
        assert_eq!(detector.dominant_speaker(t0), Some(bob.clone()));
        assert!(!detector.is_speaking(&charlie, t0));

        // Within hangover window (200ms < 300ms) bob stays active even without new loud packet.
        let t_hang = t0 + Duration::from_millis(200);
        assert!(detector.is_speaking(&bob, t_hang));

        // After hangover window (500ms > 300ms) bob stops speaking.
        let t_silent = t0 + Duration::from_millis(500);
        assert!(!detector.is_speaking(&bob, t_silent));

        // After expiry (3s > 2s) purge clears all peers.
        assert_eq!(detector.purge_expired(t0 + Duration::from_secs(3)), 3);
    }
}
