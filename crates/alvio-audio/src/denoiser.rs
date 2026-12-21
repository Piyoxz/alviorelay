//! Pure-Rust RNNoise neural speech denoiser backed by `nnnoiseless` (BSD-3-Clause).

use crate::pipeline::AudioError;
use nnnoiseless::DenoiseState;

/// Expected sample rate for RNNoise processing (48 kHz).
pub const RNNOISE_SAMPLE_RATE: u32 = 48_000;

/// Exact frame size required by RNNoise (480 samples = 10 ms at 48 kHz).
pub const RNNOISE_FRAME_SIZE: usize = DenoiseState::FRAME_SIZE;

const PCM_SCALE: f32 = 32_768.0;

/// Zero-allocation-per-frame wrapper around [`nnnoiseless::DenoiseState`].
pub struct RnnoiseDenoiser {
    state: Box<DenoiseState<'static>>,
    in_scratch: [f32; RNNOISE_FRAME_SIZE],
    out_scratch: [f32; RNNOISE_FRAME_SIZE],
}

impl RnnoiseDenoiser {
    /// Creates a new RNNoise denoiser initialized with default pre-trained weights.
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            in_scratch: [0.0; RNNOISE_FRAME_SIZE],
            out_scratch: [0.0; RNNOISE_FRAME_SIZE],
        }
    }

    /// Resets the denoiser's internal recurrent state.
    pub fn reset(&mut self) {
        self.state = DenoiseState::new();
        self.in_scratch.fill(0.0);
        self.out_scratch.fill(0.0);
    }

    /// Denoises a single 480-sample normalized `f32` frame (`[-1.0, 1.0]`).
    ///
    /// Returns the RNNoise voice activity probability (`0.0..=1.0`).
    pub fn process_frame_f32(
        &mut self,
        input: &[f32],
        output: &mut [f32],
    ) -> Result<f32, AudioError> {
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

        // nnnoiseless operates on 16-bit PCM amplitude scale [-32768.0, 32767.0].
        for (dst, &src) in self.in_scratch.iter_mut().zip(input.iter()) {
            *dst = (src.clamp(-1.0, 1.0)) * PCM_SCALE;
        }

        // Note: nnnoiseless takes `output` first, `input` second.
        let vad = self
            .state
            .process_frame(&mut self.out_scratch, &self.in_scratch);

        for (dst, &src) in output.iter_mut().zip(self.out_scratch.iter()) {
            *dst = (src / PCM_SCALE).clamp(-1.0, 1.0);
        }

        Ok(vad.clamp(0.0, 1.0))
    }

    /// Denoises a single 480-sample signed 16-bit PCM frame.
    ///
    /// Returns the RNNoise voice activity probability (`0.0..=1.0`).
    pub fn process_frame_i16(
        &mut self,
        input: &[i16],
        output: &mut [i16],
    ) -> Result<f32, AudioError> {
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

        for (dst, &src) in self.in_scratch.iter_mut().zip(input.iter()) {
            *dst = src as f32;
        }

        let vad = self
            .state
            .process_frame(&mut self.out_scratch, &self.in_scratch);

        for (dst, &src) in output.iter_mut().zip(self.out_scratch.iter()) {
            *dst = src.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }

        Ok(vad.clamp(0.0, 1.0))
    }
}

impl Default for RnnoiseDenoiser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn test_rnnoise_rejects_wrong_frame_size() {
        let mut denoiser = RnnoiseDenoiser::new();
        let bad_in = [0.0f32; 128];
        let mut out = [0.0f32; RNNOISE_FRAME_SIZE];
        assert!(denoiser.process_frame_f32(&bad_in, &mut out).is_err());
    }

    #[test]
    fn test_rnnoise_reduces_stationary_noise_energy() {
        let mut denoiser = RnnoiseDenoiser::new();
        let mut rng_state = 0x1234_5678u32;
        let mut next_noise = || {
            rng_state = rng_state
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let u = (rng_state >> 8) as f32 / (1u32 << 24) as f32;
            (u * 2.0 - 1.0) * 0.08
        };

        let mut in_frame = [0.0f32; RNNOISE_FRAME_SIZE];
        let mut out_frame = [0.0f32; RNNOISE_FRAME_SIZE];
        let mut in_energy = 0.0f32;
        let mut out_energy = 0.0f32;
        let mut last_vad = 0.0f32;

        for idx in 0..60 {
            for s in in_frame.iter_mut() {
                *s = next_noise() * 0.25;
            }
            last_vad = denoiser
                .process_frame_f32(&in_frame, &mut out_frame)
                .unwrap();
            if idx >= 30 {
                in_energy += rms(&in_frame);
                out_energy += rms(&out_frame);
            }
        }

        assert!(
            out_energy < in_energy * 0.85,
            "expected RNNoise to reduce broadband noise: in={in_energy}, out={out_energy}"
        );
        assert!(
            (0.0..=1.0).contains(&last_vad),
            "VAD probability out of bounds: {last_vad}"
        );
    }
}
