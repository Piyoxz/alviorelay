//! Full studio voice processing pipeline combining HPF, RNNoise, Noise Gate, AGC, and Limiter.

use crate::denoiser::{RnnoiseDenoiser, RNNOISE_FRAME_SIZE, RNNOISE_SAMPLE_RATE};
use crate::dynamics::{CompressorConfig, NoiseGate, NoiseGateConfig, VoiceCompressorLimiter};
use crate::filters::BiquadHighPass;
use crate::meter::{AudioLevelMeter, FrameMetrics};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use thiserror::Error;

/// Errors returned by `alvio-audio` processing operations.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// Provided audio frame length did not match the required 480-sample RNNoise frame.
    #[error("Invalid audio frame size: expected {expected} samples, got {got}")]
    InvalidFrameSize {
        /// Expected sample count (`480`).
        expected: usize,
        /// Actual provided sample count.
        got: usize,
    },

    /// Pipeline configuration parameter was invalid.
    #[error("Invalid audio pipeline configuration: {0}")]
    InvalidConfig(String),
}

/// Ready-to-use voice processing presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioPreset {
    /// Balanced conference voice: 85 Hz HPF + RNNoise + hybrid gate + gentle AGC/limiter.
    StudioVoice,
    /// Podcast/streamer punch: 95 Hz HPF + RNNoise + firmer gate + broadcast compression.
    Broadcast,
    /// Minimal low-latency cleanup: 80 Hz HPF + RNNoise only (no gate or compressor).
    CleanMinimal,
    /// Bypass all DSP stages (passthrough with metering only).
    Passthrough,
}

/// Serializable configuration for [`AudioPipeline`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioPipelineConfig {
    /// Sample rate in Hz (default `48_000`).
    pub sample_rate: u32,
    /// Enables the 2nd-order Butterworth high-pass filter.
    pub high_pass_enabled: bool,
    /// High-pass cutoff frequency in Hz.
    pub high_pass_cutoff_hz: f32,
    /// Enables RNNoise neural noise suppression.
    pub rnnoise_enabled: bool,
    /// Enables the hybrid VAD + RMS noise gate.
    pub gate_enabled: bool,
    /// Noise gate configuration.
    pub gate: NoiseGateConfig,
    /// Enables AGC + soft-knee compressor + brickwall limiter.
    pub compressor_enabled: bool,
    /// Compressor and limiter configuration.
    pub compressor: CompressorConfig,
    /// RFC 6464 `-dBov` threshold used for `FrameMetrics::is_speaking`.
    pub speaking_threshold_dbov: u8,
}

impl AudioPipelineConfig {
    /// Constructs a configuration from a predefined [`AudioPreset`].
    pub fn from_preset(preset: AudioPreset) -> Self {
        match preset {
            AudioPreset::StudioVoice => Self {
                sample_rate: RNNOISE_SAMPLE_RATE,
                high_pass_enabled: true,
                high_pass_cutoff_hz: 85.0,
                rnnoise_enabled: true,
                gate_enabled: true,
                gate: NoiseGateConfig::default(),
                compressor_enabled: true,
                compressor: CompressorConfig::default(),
                speaking_threshold_dbov: 42,
            },
            AudioPreset::Broadcast => Self {
                sample_rate: RNNOISE_SAMPLE_RATE,
                high_pass_enabled: true,
                high_pass_cutoff_hz: 95.0,
                rnnoise_enabled: true,
                gate_enabled: true,
                gate: NoiseGateConfig {
                    threshold_dbfs: -38.0,
                    vad_open_threshold: 0.5,
                    floor_gain: 0.01,
                    hold_frames: 18,
                    ..NoiseGateConfig::default()
                },
                compressor_enabled: true,
                compressor: CompressorConfig {
                    target_rms_dbfs: -15.0,
                    threshold_dbfs: -18.0,
                    ratio: 4.0,
                    max_makeup_gain_db: 15.0,
                    ..CompressorConfig::default()
                },
                speaking_threshold_dbov: 40,
            },
            AudioPreset::CleanMinimal => Self {
                sample_rate: RNNOISE_SAMPLE_RATE,
                high_pass_enabled: true,
                high_pass_cutoff_hz: 80.0,
                rnnoise_enabled: true,
                gate_enabled: false,
                gate: NoiseGateConfig::default(),
                compressor_enabled: false,
                compressor: CompressorConfig::default(),
                speaking_threshold_dbov: 42,
            },
            AudioPreset::Passthrough => Self {
                sample_rate: RNNOISE_SAMPLE_RATE,
                high_pass_enabled: false,
                high_pass_cutoff_hz: 80.0,
                rnnoise_enabled: false,
                gate_enabled: false,
                gate: NoiseGateConfig::default(),
                compressor_enabled: false,
                compressor: CompressorConfig::default(),
                speaking_threshold_dbov: 42,
            },
        }
    }
}

impl Default for AudioPipelineConfig {
    fn default() -> Self {
        Self::from_preset(AudioPreset::StudioVoice)
    }
}

/// Complete pure-Rust WebRTC voice processing chain.
pub struct AudioPipeline {
    config: AudioPipelineConfig,
    hpf: BiquadHighPass,
    denoiser: RnnoiseDenoiser,
    gate: NoiseGate,
    compressor: VoiceCompressorLimiter,
    fifo: VecDeque<f32>,
    frame_in: [f32; RNNOISE_FRAME_SIZE],
}

impl AudioPipeline {
    /// Creates a new pipeline from the given configuration.
    pub fn new(config: AudioPipelineConfig) -> Result<Self, AudioError> {
        if config.sample_rate != RNNOISE_SAMPLE_RATE && config.rnnoise_enabled {
            return Err(AudioError::InvalidConfig(format!(
                "RNNoise requires {RNNOISE_SAMPLE_RATE} Hz sample rate, got {}",
                config.sample_rate
            )));
        }
        if config.sample_rate == 0 {
            return Err(AudioError::InvalidConfig(
                "sample_rate must be greater than 0".to_string(),
            ));
        }

        let hpf = BiquadHighPass::new(config.high_pass_cutoff_hz, config.sample_rate as f32);
        Ok(Self {
            hpf,
            denoiser: RnnoiseDenoiser::new(),
            gate: NoiseGate::new(config.gate),
            compressor: VoiceCompressorLimiter::new(config.compressor),
            fifo: VecDeque::with_capacity(RNNOISE_FRAME_SIZE * 4),
            frame_in: [0.0; RNNOISE_FRAME_SIZE],
            config,
        })
    }

    /// Creates a balanced [`AudioPreset::StudioVoice`] pipeline.
    pub fn studio_voice() -> Self {
        Self::new(AudioPipelineConfig::from_preset(AudioPreset::StudioVoice))
            .expect("default studio voice config is valid")
    }

    /// Creates a punchy [`AudioPreset::Broadcast`] pipeline.
    pub fn broadcast() -> Self {
        Self::new(AudioPipelineConfig::from_preset(AudioPreset::Broadcast))
            .expect("default broadcast config is valid")
    }

    /// Creates a lightweight [`AudioPreset::CleanMinimal`] pipeline.
    pub fn clean_minimal() -> Self {
        Self::new(AudioPipelineConfig::from_preset(AudioPreset::CleanMinimal))
            .expect("default clean minimal config is valid")
    }

    /// Creates a [`AudioPreset::Passthrough`] pipeline.
    pub fn passthrough() -> Self {
        Self::new(AudioPipelineConfig::from_preset(AudioPreset::Passthrough))
            .expect("default passthrough config is valid")
    }

    /// Processes a single 480-sample normalized `f32` frame with zero heap allocations.
    pub fn process_f32_frame(
        &mut self,
        input: &[f32],
        output: &mut [f32],
    ) -> Result<FrameMetrics, AudioError> {
        if input.len() != RNNOISE_FRAME_SIZE {
            return Err(AudioError::InvalidFrameSize {
                expected: RNNOISE_FRAME_SIZE,
                got: input.len(),
            });
        }
        if output.len() != RNNOISE_FRAME_SIZE {
            return Err(AudioError::InvalidFrameSize {
                expected: RNNOISE_FRAME_SIZE,
                got: output.len(),
            });
        }

        output.copy_from_slice(input);

        if self.config.high_pass_enabled {
            self.hpf.process_in_place(output);
        }

        let vad = if self.config.rnnoise_enabled {
            self.frame_in.copy_from_slice(output);
            self.denoiser.process_frame_f32(&self.frame_in, output)?
        } else {
            let dbov =
                AudioLevelMeter::measure(output, 0.0, self.config.speaking_threshold_dbov, 0.0)
                    .rfc6464_dbov;
            if dbov <= self.config.speaking_threshold_dbov {
                1.0
            } else {
                0.0
            }
        };

        if self.config.gate_enabled {
            self.gate.process_in_place(output, vad);
        }

        let gr = if self.config.compressor_enabled {
            self.compressor.process_in_place(output)
        } else {
            0.0
        };

        Ok(AudioLevelMeter::measure(
            output,
            vad,
            self.config.speaking_threshold_dbov,
            gr,
        ))
    }

    /// Processes a single 480-sample signed 16-bit PCM frame.
    pub fn process_i16_frame(
        &mut self,
        input: &[i16],
        output: &mut [i16],
    ) -> Result<FrameMetrics, AudioError> {
        if input.len() != RNNOISE_FRAME_SIZE {
            return Err(AudioError::InvalidFrameSize {
                expected: RNNOISE_FRAME_SIZE,
                got: input.len(),
            });
        }
        if output.len() != RNNOISE_FRAME_SIZE {
            return Err(AudioError::InvalidFrameSize {
                expected: RNNOISE_FRAME_SIZE,
                got: output.len(),
            });
        }

        let mut in_f32 = [0.0f32; RNNOISE_FRAME_SIZE];
        let mut out_f32 = [0.0f32; RNNOISE_FRAME_SIZE];
        for (dst, &src) in in_f32.iter_mut().zip(input.iter()) {
            *dst = src as f32 / 32_768.0;
        }
        let metrics = self.process_f32_frame(&in_f32, &mut out_f32)?;
        for (dst, &src) in output.iter_mut().zip(out_f32.iter()) {
            *dst = (src.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        }
        Ok(metrics)
    }

    /// Processes arbitrary-length `f32` audio chunks (e.g. 128, 512, or 960 samples).
    ///
    /// Samples are queued internally and emitted in complete 480-sample RNNoise frames,
    /// returning all processed samples and the latest frame's telemetry (if at least one
    /// frame completed).
    pub fn process_f32_stream(&mut self, input: &[f32]) -> (Vec<f32>, Option<FrameMetrics>) {
        self.fifo.extend(input.iter().copied());
        let complete_frames = self.fifo.len() / RNNOISE_FRAME_SIZE;
        let mut processed = Vec::with_capacity(complete_frames * RNNOISE_FRAME_SIZE);
        let mut last_metrics = None;

        while self.fifo.len() >= RNNOISE_FRAME_SIZE {
            let mut local_in = [0.0f32; RNNOISE_FRAME_SIZE];
            let mut local_out = [0.0f32; RNNOISE_FRAME_SIZE];
            for slot in local_in.iter_mut() {
                *slot = self.fifo.pop_front().unwrap_or(0.0);
            }
            if let Ok(metrics) = self.process_f32_frame(&local_in, &mut local_out) {
                processed.extend_from_slice(&local_out);
                last_metrics = Some(metrics);
            }
        }

        (processed, last_metrics)
    }

    /// Returns the number of queued samples waiting to form the next 480-sample frame.
    pub fn pending_samples(&self) -> usize {
        self.fifo.len()
    }

    /// Resets all DSP states and clears any queued stream samples.
    pub fn reset(&mut self) {
        self.hpf.reset();
        self.denoiser.reset();
        self.gate.reset();
        self.compressor.reset();
        self.fifo.clear();
    }

    /// Returns the active pipeline configuration.
    pub const fn config(&self) -> &AudioPipelineConfig {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_stream_arbitrary_chunks() {
        let mut pipeline = AudioPipeline::studio_voice();

        let (out1, m1) = pipeline.process_f32_stream(&[0.01f32; 128]);
        assert!(out1.is_empty());
        assert!(m1.is_none());
        assert_eq!(pipeline.pending_samples(), 128);

        let (out2, m2) = pipeline.process_f32_stream(&[0.01f32; 512]);
        assert_eq!(out2.len(), RNNOISE_FRAME_SIZE);
        assert!(m2.is_some());
        assert_eq!(pipeline.pending_samples(), 160);
    }

    #[test]
    fn test_pipeline_invalid_sample_rate_rejected() {
        let mut cfg = AudioPipelineConfig::from_preset(AudioPreset::StudioVoice);
        cfg.sample_rate = 16_000;
        assert!(AudioPipeline::new(cfg).is_err());
    }

    #[test]
    fn test_pipeline_i16_and_passthrough() {
        let mut pipe = AudioPipeline::passthrough();
        let input = [1200i16; RNNOISE_FRAME_SIZE];
        let mut output = [0i16; RNNOISE_FRAME_SIZE];
        let metrics = pipe.process_i16_frame(&input, &mut output).unwrap();
        assert!(metrics.rms_dbfs < 0.0);
        assert!((output[0] - input[0]).abs() <= 2);
    }
}
