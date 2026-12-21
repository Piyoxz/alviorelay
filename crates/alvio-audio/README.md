# alvio-audio

> **Pure-Rust studio voice DSP and RNNoise neural denoising engine for AlvioRelay WebRTC.**

[![crates.io](https://img.shields.io/crates/v/alvio-audio.svg)](https://crates.io/crates/alvio-audio)
[![docs.rs](https://docs.rs/alvio-audio/badge.svg)](https://docs.rs/alvio-audio)
[![MSRV](https://img.shields.io/badge/rust-1.80%2B-orange.svg)](https://www.rust-lang.org)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

`alvio-audio` wraps [`nnnoiseless`](https://crates.io/crates/nnnoiseless) (pure-Rust RNNoise, BSD-3-Clause, zero C dependencies) into a zero-allocation-per-frame studio voice pipeline for native clients, desktop apps, and server egress workers.

## Processing Chain

`Input PCM (48 kHz)` → `Butterworth High-Pass Filter (85 Hz)` → `RNNoise Neural Denoiser + VAD` → `Hybrid Noise Gate` → `AGC + Soft-Knee Compressor + Brickwall Limiter (-1 dBFS)` → `RFC 6464 Audio Level Meter`

## Installation

```toml
[dependencies]
alvio-audio = "0.1"
```

## Quick Example

```rust
use alvio_audio::{AudioPipeline, RNNOISE_FRAME_SIZE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = AudioPipeline::studio_voice();
    let input = [0.0f32; RNNOISE_FRAME_SIZE];
    let mut output = [0.0f32; RNNOISE_FRAME_SIZE];

    let metrics = pipeline.process_f32_frame(&input, &mut output)?;
    println!("rms={} dBFS dbov={} vad={}", metrics.rms_dbfs, metrics.rfc6464_dbov, metrics.vad_probability);
    Ok(())
}
```

Run the example:

```bash
cargo run -p alvio-audio --example studio_voice
```

## License

Dual-licensed under Apache-2.0 or MIT.
