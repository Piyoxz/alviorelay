//! Hybrid VAD/RMS noise gate, AGC, soft-knee compressor, and brickwall peak limiter.

use serde::{Deserialize, Serialize};

/// Configuration for the hybrid VAD + RMS [`NoiseGate`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NoiseGateConfig {
    /// RMS threshold in dBFS below which the gate closes when VAD is low.
    pub threshold_dbfs: f32,
    /// RNNoise VAD probability above which the gate opens immediately.
    pub vad_open_threshold: f32,
    /// Gain floor applied when the gate is closed (0.0 = mute, 0.05 ≈ -26 dB).
    pub floor_gain: f32,
    /// Attack smoothing coefficient per frame (`0.0..=1.0`).
    pub attack: f32,
    /// Release smoothing coefficient per frame (`0.0..=1.0`).
    pub release: f32,
    /// Number of 10 ms frames to hold the gate open after speech stops.
    pub hold_frames: u32,
}

impl Default for NoiseGateConfig {
    fn default() -> Self {
        Self {
            threshold_dbfs: -42.0,
            vad_open_threshold: 0.45,
            floor_gain: 0.02,
            attack: 0.85,
            release: 0.22,
            hold_frames: 15,
        }
    }
}

/// Smooth frame-level noise gate driven by both RNNoise VAD and frame RMS energy.
#[derive(Debug, Clone)]
pub struct NoiseGate {
    config: NoiseGateConfig,
    gain: f32,
    hold_remaining: u32,
}

impl NoiseGate {
    /// Creates a new noise gate with the supplied configuration.
    pub fn new(config: NoiseGateConfig) -> Self {
        Self {
            config,
            gain: 1.0,
            hold_remaining: 0,
        }
    }

    /// Processes a single frame in place using `vad_probability` (`0.0..=1.0`).
    pub fn process_in_place(&mut self, samples: &mut [f32], vad_probability: f32) {
        if samples.is_empty() {
            return;
        }
        let rms = frame_rms(samples);
        let rms_dbfs = linear_to_dbfs(rms);

        let should_open = vad_probability >= self.config.vad_open_threshold
            || rms_dbfs >= self.config.threshold_dbfs;

        let target_gain = if should_open {
            self.hold_remaining = self.config.hold_frames;
            1.0
        } else if self.hold_remaining > 0 {
            self.hold_remaining -= 1;
            1.0
        } else {
            self.config.floor_gain.clamp(0.0, 1.0)
        };

        let coeff = if target_gain > self.gain {
            self.config.attack.clamp(0.05, 1.0)
        } else {
            self.config.release.clamp(0.01, 1.0)
        };

        let start_gain = self.gain;
        let end_gain = start_gain + coeff * (target_gain - start_gain);
        let denom = samples.len().max(1) as f32;
        for (idx, sample) in samples.iter_mut().enumerate() {
            let t = (idx + 1) as f32 / denom;
            let g = start_gain + t * (end_gain - start_gain);
            *sample *= g;
        }
        self.gain = end_gain;
    }

    /// Resets envelope gain and hold timer.
    pub fn reset(&mut self) {
        self.gain = 1.0;
        self.hold_remaining = 0;
    }
}

/// Configuration for [`VoiceCompressorLimiter`] (AGC + soft-knee compressor + brickwall limiter).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CompressorConfig {
    /// Target RMS speech level in dBFS for automatic gain control.
    pub target_rms_dbfs: f32,
    /// Maximum automatic makeup gain in dB.
    pub max_makeup_gain_db: f32,
    /// Compressor threshold in dBFS.
    pub threshold_dbfs: f32,
    /// Compression ratio above threshold (for example `3.0` for 3:1).
    pub ratio: f32,
    /// Soft knee width in dB around `threshold_dbfs`.
    pub knee_db: f32,
    /// Brickwall peak ceiling in linear amplitude (default `0.891` ≈ `-1.0 dBFS`).
    pub limiter_ceiling: f32,
    /// Envelope smoothing coefficient per frame (`0.0..=1.0`).
    pub smoothing: f32,
}

impl Default for CompressorConfig {
    fn default() -> Self {
        Self {
            target_rms_dbfs: -18.0,
            max_makeup_gain_db: 12.0,
            threshold_dbfs: -16.0,
            ratio: 3.0,
            knee_db: 6.0,
            limiter_ceiling: 0.891_25,
            smoothing: 0.25,
        }
    }
}

/// Automatic gain control, soft-knee compressor, and brickwall peak limiter.
#[derive(Debug, Clone)]
pub struct VoiceCompressorLimiter {
    config: CompressorConfig,
    current_gain_db: f32,
}

impl VoiceCompressorLimiter {
    /// Creates a new dynamics processor with the given configuration.
    pub fn new(config: CompressorConfig) -> Self {
        Self {
            config,
            current_gain_db: 0.0,
        }
    }

    /// Processes a single audio frame in place and returns the applied gain reduction in dB
    /// (`>= 0.0`). Guarantees output peaks never exceed `limiter_ceiling`.
    pub fn process_in_place(&mut self, samples: &mut [f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        for s in samples.iter_mut() {
            if !s.is_finite() {
                *s = 0.0;
            }
        }
        let rms = frame_rms(samples);
        let rms_dbfs = linear_to_dbfs(rms);

        let max_gain = self.config.max_makeup_gain_db.max(-12.0);
        let desired_agc_db = if rms_dbfs > -48.0 {
            (self.config.target_rms_dbfs - rms_dbfs).clamp(-12.0, max_gain)
        } else {
            0.0
        };

        let level_after_agc_db = rms_dbfs + desired_agc_db;
        let compression_gr_db = self.compute_gain_reduction_db(level_after_agc_db);
        let target_gain_db = desired_agc_db - compression_gr_db;

        let alpha = self.config.smoothing.clamp(0.05, 1.0);
        let start_db = if self.current_gain_db.is_finite() {
            self.current_gain_db
        } else {
            0.0
        };
        let end_db = start_db + alpha * (target_gain_db - start_db);

        let ceiling = self.config.limiter_ceiling.clamp(0.1, 1.0);
        let denom = samples.len().max(1) as f32;
        let mut peak_after = 0.0f32;

        for (idx, sample) in samples.iter_mut().enumerate() {
            let t = (idx + 1) as f32 / denom;
            let gain = db_to_linear(start_db + t * (end_db - start_db));
            let amplified = *sample * gain;
            peak_after = peak_after.max(amplified.abs());
            *sample = amplified.clamp(-ceiling, ceiling);
        }

        self.current_gain_db = end_db;
        let limiter_gr = if peak_after > ceiling {
            linear_to_dbfs(peak_after) - linear_to_dbfs(ceiling)
        } else {
            0.0
        };
        (compression_gr_db + limiter_gr).max(0.0)
    }

    /// Resets smoothed gain state to 0 dB.
    pub fn reset(&mut self) {
        self.current_gain_db = 0.0;
    }

    fn compute_gain_reduction_db(&self, input_db: f32) -> f32 {
        let ratio = self.config.ratio.max(1.0);
        let slope = 1.0 - 1.0 / ratio;
        let threshold = self.config.threshold_dbfs;
        let knee = self.config.knee_db.max(0.0);

        if knee <= 0.0 {
            return if input_db > threshold {
                (input_db - threshold) * slope
            } else {
                0.0
            };
        }

        let half_knee = knee * 0.5;
        if input_db <= threshold - half_knee {
            0.0
        } else if input_db >= threshold + half_knee {
            (input_db - threshold) * slope
        } else {
            let x = input_db - threshold + half_knee;
            slope * (x * x) / (2.0 * knee)
        }
    }
}

pub(crate) fn frame_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

pub(crate) fn linear_to_dbfs(amplitude: f32) -> f32 {
    if amplitude <= 1.0e-6 {
        -120.0
    } else {
        (20.0 * amplitude.log10()).max(-120.0)
    }
}

fn db_to_linear(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_noise_gate_attenuates_silence_after_hold() {
        let mut gate = NoiseGate::new(NoiseGateConfig {
            hold_frames: 2,
            floor_gain: 0.01,
            release: 0.8,
            ..NoiseGateConfig::default()
        });
        let mut quiet = [0.001f32; 480];
        for _ in 0..10 {
            quiet.fill(0.001);
            gate.process_in_place(&mut quiet, 0.02);
        }
        assert!(frame_rms(&quiet) < 0.0002);
    }

    #[test]
    fn test_limiter_prevents_clipping() {
        let cfg = CompressorConfig::default();
        let mut comp = VoiceCompressorLimiter::new(cfg);
        let mut loud = [1.5f32; 480];
        let gr = comp.process_in_place(&mut loud);
        assert!(gr > 0.0);
        for &s in &loud {
            assert!(
                s.abs() <= cfg.limiter_ceiling + 1.0e-5,
                "sample exceeded brickwall ceiling: {s}"
            );
        }
    }
}
