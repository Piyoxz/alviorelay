//! 2nd-order Butterworth high-pass filter for removing low-frequency rumble and DC offset.

use std::f32::consts::PI;

/// Biquad 2nd-order Butterworth high-pass filter (Direct Form II Transposed).
#[derive(Debug, Clone)]
pub struct BiquadHighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadHighPass {
    /// Designs a 2nd-order Butterworth high-pass filter at `cutoff_hz` for `sample_rate`.
    pub fn new(cutoff_hz: f32, sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.max(16.0)
        } else {
            48_000.0
        };
        let fc = cutoff_hz.clamp(5.0, (sr * 0.45).max(5.0));
        let w0 = 2.0 * PI * fc / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / std::f32::consts::SQRT_2;

        let b0 = (1.0 + cos_w0) * 0.5;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Processes a single audio sample through the filter.
    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let safe_x = if x.is_finite() { x } else { 0.0 };
        let y = self.b0 * safe_x + self.z1;
        self.z1 = self.b1 * safe_x - self.a1 * y + self.z2;
        self.z2 = self.b2 * safe_x - self.a2 * y;
        if y.is_finite() {
            y
        } else {
            self.z1 = 0.0;
            self.z2 = 0.0;
            0.0
        }
    }

    /// Filters a mutable buffer of audio samples in place.
    pub fn process_in_place(&mut self, buf: &mut [f32]) {
        for sample in buf.iter_mut() {
            *sample = self.process_sample(*sample);
        }
    }

    /// Resets internal filter delay state to zero.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    #[test]
    fn test_high_pass_attenuates_rumble_and_preserves_voice() {
        let sr = 48_000.0;
        let mut hpf_low = BiquadHighPass::new(85.0, sr);
        let mut low_sine: Vec<f32> = (0..4800)
            .map(|i| (2.0 * PI * 25.0 * i as f32 / sr).sin() * 0.5)
            .collect();
        let low_in_rms = rms(&low_sine[2400..]);
        hpf_low.process_in_place(&mut low_sine);
        let low_out_rms = rms(&low_sine[2400..]);
        assert!(
            low_out_rms < low_in_rms * 0.15,
            "expected strong 25 Hz rumble attenuation: in={low_in_rms}, out={low_out_rms}"
        );

        let mut hpf_voice = BiquadHighPass::new(85.0, sr);
        let mut voice_sine: Vec<f32> = (0..4800)
            .map(|i| (2.0 * PI * 1000.0 * i as f32 / sr).sin() * 0.5)
            .collect();
        let voice_in_rms = rms(&voice_sine[2400..]);
        hpf_voice.process_in_place(&mut voice_sine);
        let voice_out_rms = rms(&voice_sine[2400..]);
        assert!(
            voice_out_rms > voice_in_rms * 0.95,
            "expected 1 kHz voice preservation: in={voice_in_rms}, out={voice_out_rms}"
        );
    }
}
