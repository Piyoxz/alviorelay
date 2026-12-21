//! Audio frame telemetry and RFC 6464 `-dBov` level calculation.

use crate::dynamics::{frame_rms, linear_to_dbfs};
use serde::{Deserialize, Serialize};

/// Telemetry measured for a single processed audio frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameMetrics {
    /// Root-mean-square level in dBFS (`-120.0..=0.0`).
    pub rms_dbfs: f32,
    /// Peak absolute sample level in dBFS (`-120.0..=0.0`).
    pub peak_dbfs: f32,
    /// RFC 6464 audio level in `-dBov` (`0` = loudest, `127` = silence).
    pub rfc6464_dbov: u8,
    /// RNNoise voice activity probability (`0.0..=1.0`).
    pub vad_probability: f32,
    /// Whether the frame is classified as active speech.
    pub is_speaking: bool,
    /// Gain reduction applied by the compressor/limiter in dB (`>= 0.0`).
    pub gain_reduction_db: f32,
}

/// Computes RFC 6464 and studio meter telemetry for processed PCM frames.
pub struct AudioLevelMeter;

impl AudioLevelMeter {
    /// Measures RMS, peak, RFC 6464 `-dBov`, and speech state for `samples`.
    pub fn measure(
        samples: &[f32],
        vad_probability: f32,
        speaking_threshold_dbov: u8,
        gain_reduction_db: f32,
    ) -> FrameMetrics {
        let rms = frame_rms(samples);
        let peak = samples.iter().fold(0.0f32, |acc, &s| acc.max(s.abs()));

        let rms_dbfs = linear_to_dbfs(rms);
        let peak_dbfs = linear_to_dbfs(peak);
        let rfc6464_dbov = if rms <= 1.0e-6 {
            127
        } else {
            (-rms_dbfs).round().clamp(0.0, 127.0) as u8
        };
        let vad = vad_probability.clamp(0.0, 1.0);
        let is_speaking = vad >= 0.45 && rfc6464_dbov <= speaking_threshold_dbov;

        FrameMetrics {
            rms_dbfs,
            peak_dbfs,
            rfc6464_dbov,
            vad_probability: vad,
            is_speaking,
            gain_reduction_db: gain_reduction_db.max(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audio_level_meter_silence_and_loud() {
        let silence = [0.0f32; 480];
        let s_metrics = AudioLevelMeter::measure(&silence, 0.0, 42, 0.0);
        assert_eq!(s_metrics.rfc6464_dbov, 127);
        assert!(!s_metrics.is_speaking);

        let loud = [0.5f32; 480];
        let l_metrics = AudioLevelMeter::measure(&loud, 0.92, 42, 1.5);
        assert!(l_metrics.rfc6464_dbov < 10);
        assert!(l_metrics.is_speaking);
        assert_eq!(l_metrics.gain_reduction_db, 1.5);
    }
}
