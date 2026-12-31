//! Speech to text with whisper.cpp. Everything runs on this computer.
//! The model is loaded for each request and released afterwards, so idle memory stays low.
use std::path::Path;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const SAMPLE_RATE: usize = 16_000;
/// Whisper ignores audio shorter than one second, so short commands are padded with silence.
const MIN_SAMPLES: usize = SAMPLE_RATE * 5 / 4;
/// Names Whisper would otherwise mishear. Deliberately no commands: on silence Whisper can
/// repeat its hint, and that must never become an action.
const VOCABULARY: &str =
    "Neo, Firefox, Brave, Visual Studio Code, YouTube, GitHub, Ubuntu, RAM, CPU, Rust, Java.";

/// Turns 16 kHz mono audio into text. Returns an empty string if no words were found.
pub fn transcribe(model: &Path, language: &str, audio: &[f32]) -> Result<String, String> {
    whisper_rs::install_logging_hooks(); // Keeps the engine's debug output off the terminal.
    let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
        .map_err(|e| failed("load", e))?;
    let mut state = context.create_state().map_err(|e| failed("prepare", e))?;

    let mut params = FullParams::new(SamplingStrategy::BeamSearch {
        // Trying a few readings at once mishears less than taking the first.
        beam_size: 3,
        patience: -1.0,
    });
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    params.set_n_threads((cores / 2).clamp(1, 4) as i32);
    params.set_language(Some(language));
    if language == "en" {
        params.set_initial_prompt(VOCABULARY);
    }
    params.set_no_context(true);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_print_special(false);

    let mut samples = louder(audio);
    samples.resize(samples.len().max(MIN_SAMPLES), 0.0);
    state
        .full(params, &samples)
        .map_err(|e| failed("recognise", e))?;

    let mut text = String::new();
    for i in 0..state.full_n_segments() {
        if let Some(segment) = state.get_segment(i) {
            text.push_str(&segment.to_str_lossy().map_err(|e| failed("read", e))?);
        }
    }
    Ok(clean(&text))
}

/// Raises a quiet recording to a normal level. Near silence is left alone.
fn louder(audio: &[f32]) -> Vec<f32> {
    let peak = audio.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let gain = if (0.02..0.5).contains(&peak) {
        (0.7 / peak).min(10.0)
    } else {
        1.0
    };
    audio.iter().map(|s| s * gain).collect()
}

fn failed(step: &str, error: whisper_rs::WhisperError) -> String {
    eprintln!("speech {step}: {error}");
    "Speech recognition failed. Try removing and downloading the model again.".into()
}

/// Drops Whisper's sound labels, such as `[BLANK_AUDIO]` or `(wind blowing)`.
fn clean(text: &str) -> String {
    let mut depth = 0u32;
    let spoken: String = text
        .chars()
        .filter(|c| match c {
            '[' | '(' => {
                depth += 1;
                false
            }
            ']' | ')' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect();
    spoken.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raises_only_quiet_speech() {
        assert!((louder(&[0.1, -0.05])[0] - 0.7).abs() < 1e-6);
        assert_eq!(louder(&[0.001]), [0.001]);
        assert_eq!(louder(&[0.9]), [0.9]);
    }

    #[test]
    fn removes_sound_labels() {
        assert_eq!(clean(" [BLANK_AUDIO] "), "");
        assert_eq!(clean(" Open  Firefox. (door slams)"), "Open Firefox.");
    }

    #[test]
    fn reports_a_bad_model_instead_of_crashing() {
        let path = std::env::temp_dir().join(format!("vox-bad-{}.bin", std::process::id()));
        std::fs::write(&path, b"not a model").unwrap();
        assert!(transcribe(&path, "en", &[0.0; 100]).is_err());
        std::fs::remove_file(path).unwrap();
    }

    // VOX_MODEL is a model file, VOX_WAV a 16 kHz mono 16-bit recording.
    #[test]
    #[ignore]
    fn transcribes_a_recording() {
        let bytes = std::fs::read(std::env::var("VOX_WAV").unwrap()).unwrap();
        let (samples, _) = bytes[44..].as_chunks::<2>();
        let audio: Vec<f32> = samples
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
            .collect();
        let model = std::env::var("VOX_MODEL").unwrap();
        let started = std::time::Instant::now();
        let text = transcribe(Path::new(&model), "en", &audio).unwrap();
        println!("{:?}: {text}", started.elapsed());
    }
}
