use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use dictation::{DictationError, Recognizer, WhisperRecognizer, cards, main_device};

const RATE: u32 = 16_000;

/// espeak-ng writes at its own rate; linear interpolation down to 16 kHz is enough for a test.
fn spoken(text: &str, dir: &Path) -> Option<Vec<f32>> {
    let wav = dir.join("spoken.wav");
    let made = Command::new("espeak-ng").args(["-v", "es", "-w"]).arg(&wav).arg(text).status();
    if !made.is_ok_and(|status| status.success()) {
        eprintln!("skipped: espeak-ng is not installed");
        return None;
    }
    let mut reader = hound::WavReader::open(&wav).unwrap();
    let spec = reader.spec();
    assert_eq!(spec.channels, 1);
    let samples: Vec<f32> =
        reader.samples::<i16>().map(|s| f32::from(s.unwrap()) / f32::from(i16::MAX)).collect();
    let step = f64::from(spec.sample_rate) / f64::from(RATE);
    let length = (samples.len() as f64 / step) as usize;
    Some(
        (0..length)
            .map(|i| {
                let at = i as f64 * step;
                let below = at as usize;
                let above = (below + 1).min(samples.len() - 1);
                let weight = (at - below as f64) as f32;
                samples[below] * (1.0 - weight) + samples[above] * weight
            })
            .collect(),
    )
}

fn recognizer() -> WhisperRecognizer {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let model = PathBuf::from(std::env::var("KAVVERNA_TEST_MODEL").expect("KAVVERNA_TEST_MODEL"));
    let vad = std::env::var("KAVVERNA_TEST_VAD").ok().map(PathBuf::from);
    for card in cards() {
        eprintln!("card {}: {} (integrated: {})", card.index, card.description, card.integrated);
    }
    let device = main_device();
    eprintln!("chosen: {device:?}");
    WhisperRecognizer::load(&model, vad.as_deref(), device, "es").unwrap()
}

fn transcribed(text: &str) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let audio = spoken(text, dir.path())?;
    let segments = recognizer().transcribe(&audio, "").unwrap();
    let heard: String = segments.iter().map(|s| s.text.as_str()).collect();
    eprintln!("heard: {heard:?} in {segments:?}");
    Some(heard.to_lowercase())
}

#[test]
#[ignore = "needs a model at $KAVVERNA_TEST_MODEL and a Vulkan device"]
fn spanish_speech_comes_back_as_text() {
    if let Some(heard) = transcribed("Hola, esto es una prueba de dictado.") {
        assert!(heard.contains("prueba de dictado"), "{heard}");
    }
}

#[test]
#[ignore = "needs a model at $KAVVERNA_TEST_MODEL and a Vulkan device"]
fn a_single_word_shorter_than_a_second_is_heard() {
    if let Some(heard) = transcribed("Hola") {
        assert!(heard.contains("hola"), "{heard}");
    }
}

#[test]
#[ignore = "needs a model at $KAVVERNA_TEST_MODEL and a Vulkan device"]
fn speech_after_a_pause_keeps_its_place_in_the_recording() {
    // Without VAD whisper.cpp itself times the first segment from 0 over leading silence.
    if std::env::var_os("KAVVERNA_TEST_VAD").is_none() {
        eprintln!("skipped: needs the Silero model at $KAVVERNA_TEST_VAD");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let Some(words) = spoken("Esto es una prueba de dictado.", dir.path()) else { return };
    let mut audio = vec![0.0; 3 * RATE as usize];
    audio.extend(words);
    let segments = recognizer().transcribe(&audio, "").unwrap();
    eprintln!("{segments:?}");
    assert!(segments[0].start >= Duration::from_millis(2500), "{segments:?}");
}

#[test]
#[ignore = "needs a model at $KAVVERNA_TEST_MODEL and a Vulkan device"]
fn raising_the_flag_from_another_thread_stops_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let Some(words) = spoken("Hola, esto es una prueba de dictado.", dir.path()) else { return };
    let audio: Vec<f32> = words.iter().copied().cycle().take(180 * RATE as usize).collect();
    let flag = Arc::new(AtomicBool::new(false));
    let mut recognizer = recognizer().abort_on(Arc::clone(&flag));
    recognizer.transcribe(&audio, "").unwrap();

    let began = Instant::now();
    recognizer.transcribe(&audio, "").unwrap();
    let whole = began.elapsed();

    let raiser = Arc::clone(&flag);
    let began = Instant::now();
    let stopper = thread::spawn(move || {
        thread::sleep(whole / 10);
        raiser.store(true, Ordering::Relaxed);
    });
    let stopped = recognizer.transcribe(&audio, "");
    let aborted = began.elapsed();
    stopper.join().unwrap();
    eprintln!("whole pass {whole:?}, aborted pass {aborted:?}");
    assert!(matches!(stopped, Err(DictationError::Aborted)), "{stopped:?}");
    assert!(aborted < whole / 2, "whole {whole:?}, aborted {aborted:?}");

    flag.store(false, Ordering::Relaxed);
    assert!(recognizer.transcribe(&audio, "").is_ok(), "lowering the flag makes it usable again");
}
