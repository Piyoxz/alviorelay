use alvio_audio::{AudioPipeline, RNNOISE_FRAME_SIZE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = AudioPipeline::studio_voice();
    let mut input = [0.0f32; RNNOISE_FRAME_SIZE];
    let mut output = [0.0f32; RNNOISE_FRAME_SIZE];

    // Feed 10 frames of subtle room hiss followed by a 440 Hz test tone.
    for frame_idx in 0..15 {
        for (i, sample) in input.iter_mut().enumerate() {
            let t = (frame_idx * RNNOISE_FRAME_SIZE + i) as f32 / 48_000.0;
            let hiss = ((i * 73 + frame_idx * 17) as f32).sin() * 0.015;
            let voice = if frame_idx >= 10 {
                (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.25
            } else {
                0.0
            };
            *sample = hiss + voice;
        }

        let metrics = pipeline.process_f32_frame(&input, &mut output)?;
        if frame_idx == 9 || frame_idx == 14 {
            println!(
                "frame={frame_idx:02} rms={:.1} dBFS dbov={} vad={:.2} speaking={} gr={:.2} dB",
                metrics.rms_dbfs,
                metrics.rfc6464_dbov,
                metrics.vad_probability,
                metrics.is_speaking,
                metrics.gain_reduction_db
            );
        }
    }

    Ok(())
}
