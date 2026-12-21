//! Pure-Rust studio voice processing and RNNoise neural denoising for
//! [AlvioRelay](https://github.com/Piyoxz/alviorelay).
//!
//! Powered by [`nnnoiseless`](https://crates.io/crates/nnnoiseless) (BSD-3-Clause, derived from
//! Xiph's RNNoise), with zero C dependencies and zero heap allocations per 10 ms frame.
//!
//! # Quick Example
//!
//! ```
//! use alvio_audio::{AudioPipeline, RNNOISE_FRAME_SIZE};
//!
//! let mut pipeline = AudioPipeline::studio_voice();
//! let input = [0.0f32; RNNOISE_FRAME_SIZE];
//! let mut output = [0.0f32; RNNOISE_FRAME_SIZE];
//!
//! let metrics = pipeline.process_f32_frame(&input, &mut output)?;
//! assert!(!metrics.is_speaking);
//! # Ok::<(), alvio_audio::AudioError>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod denoiser;
pub mod dynamics;
pub mod filters;
pub mod meter;
pub mod pipeline;

pub use denoiser::{RnnoiseDenoiser, RNNOISE_FRAME_SIZE, RNNOISE_SAMPLE_RATE};
pub use dynamics::{CompressorConfig, NoiseGate, NoiseGateConfig, VoiceCompressorLimiter};
pub use filters::BiquadHighPass;
pub use meter::{AudioLevelMeter, FrameMetrics};
pub use pipeline::{AudioError, AudioPipeline, AudioPipelineConfig, AudioPreset};
