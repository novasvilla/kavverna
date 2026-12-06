//! Dictates from the microphone, or from a 16 kHz mono recording, and prints what was heard.
//!
//! cargo run -p dictation --example dictate -- <model> [seconds]
//!     [--vad <path>] [--language <code>] [--wav <path>]

use dictation::{
    AudioSource, Config, Device, Dictation, Microphone, Pace, Progress, Vocabulary, WavSource,
    WhisperRecognizer, cards, main_device,
};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str =
    "usage: dictate <model> [seconds] [--vad <path>] [--language <code>] [--wav <path>]";
const DEFAULT_SECONDS: f64 = 8.0;
/// Lets the last live pass and the source's own pacing catch up with the end of a recording.
const WAV_TAIL: Duration = Duration::from_millis(500);
const BAR: usize = 10;
const QUIETEST_DB: f32 = -60.0;
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";
const CLEAR_LINE: &str = "\r\x1b[2K";

struct Arguments {
    model: PathBuf,
    seconds: Option<f64>,
    vad: Option<PathBuf>,
    language: String,
    wav: Option<PathBuf>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,dictation=info")),
        )
        .init();
    let arguments = match parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(reason) => {
            eprintln!("{reason}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match dictate(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{CLEAR_LINE}{reason}");
            ExitCode::FAILURE
        }
    }
}

fn parse(mut words: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut positional = Vec::new();
    let (mut vad, mut language, mut wav) = (None, "es".to_owned(), None);
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} needs a value"));
        match word.as_str() {
            "--vad" => vad = Some(PathBuf::from(value()?)),
            "--language" => language = value()?,
            "--wav" => wav = Some(PathBuf::from(value()?)),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ => positional.push(word),
        }
    }
    let mut positional = positional.into_iter();
    let model = positional.next().ok_or("no model given")?.into();
    let seconds = positional
        .next()
        .map(|s| {
            s.parse::<f64>()
                .ok()
                .filter(|s| s.is_finite() && *s > 0.0)
                .ok_or(format!("{s} is not seconds"))
        })
        .transpose()?;
    if let Some(extra) = positional.next() {
        return Err(format!("unexpected argument {extra}"));
    }
    Ok(Arguments { model, seconds, vad, language, wav })
}

fn dictate(arguments: &Arguments) -> Result<(), String> {
    let device = main_device();
    let loading = Instant::now();
    let recognizer = WhisperRecognizer::load(
        &arguments.model,
        arguments.vad.as_deref(),
        device,
        &arguments.language,
    )
    .map_err(|e| e.to_string())?;
    let load_time = loading.elapsed();

    let (source, length): (Box<dyn AudioSource>, Duration) = match &arguments.wav {
        Some(path) => {
            let length = arguments.seconds.map_or_else(
                || recording_length(path).map(|length| length + WAV_TAIL),
                |s| Ok(Duration::from_secs_f64(s)),
            )?;
            (Box::new(WavSource::open(path).map_err(|e| e.to_string())?), length)
        }
        None => (
            Box::new(Microphone::open(None).map_err(|e| e.to_string())?),
            Duration::from_secs_f64(arguments.seconds.unwrap_or(DEFAULT_SECONDS)),
        ),
    };

    let config = Config {
        language: arguments.language.clone(),
        vocabulary: vocabulary(),
        live_every: Duration::from_millis(500),
        live_window: Duration::from_secs(25),
        pace: Pace::default(),
    };
    let width = terminal_width();
    let recording = Instant::now();
    let dictation = Dictation::start(config, source, Box::new(recognizer), move |progress| {
        let mut err = std::io::stderr().lock();
        let _ = write!(err, "{CLEAR_LINE}{}", status_line(&progress, width));
        let _ = err.flush();
    });
    std::thread::sleep(length);
    let recorded = recording.elapsed();

    let finishing = Instant::now();
    let (text, _) = dictation.finish();
    let final_pass = finishing.elapsed();
    eprint!("{CLEAR_LINE}");
    println!("{}", text.map_err(|e| e.to_string())?);
    eprintln!(
        "model load {:.2} s, recording {:.1} s, final pass {:.2} s, on {}",
        load_time.as_secs_f64(),
        recorded.as_secs_f64(),
        final_pass.as_secs_f64(),
        device_name(device)
    );
    Ok(())
}

fn vocabulary() -> Vocabulary {
    let words =
        ["Kavverna", "PipeWire", "KDE", "Claude Code", "cargo", "pactl", "GitHub", "pull request"];
    let replacements = [("caverna", "Kavverna"), ("pywire", "PipeWire"), ("piwire", "PipeWire")];
    Vocabulary {
        words: words.map(str::to_owned).to_vec(),
        replacements: replacements
            .map(|(alias, word)| (alias.to_owned(), word.to_owned()))
            .to_vec(),
    }
}

fn recording_length(path: &std::path::Path) -> Result<Duration, String> {
    let reader = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = reader.spec();
    Ok(Duration::from_secs_f64(f64::from(reader.duration()) / f64::from(spec.sample_rate)))
}

fn device_name(device: Device) -> String {
    match device {
        Device::Gpu(index) => cards()
            .into_iter()
            .find(|card| card.index == index)
            .map_or_else(|| format!("card {index}"), |card| card.description),
        Device::Cpu => "the processor".to_owned(),
    }
}

/// `COLUMNS` when the shell exports it; otherwise the narrowest common terminal, since a line
/// that wraps can no longer be rewritten in place.
fn terminal_width() -> usize {
    std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(80)
}

fn status_line(progress: &Progress, width: usize) -> String {
    let room = width.saturating_sub(BAR + 2);
    let separator =
        if progress.settled.is_empty() || progress.tentative.is_empty() { "" } else { " " };
    let settled: Vec<char> = format!("{}{separator}", progress.settled).chars().collect();
    let tentative: Vec<char> = progress.tentative.chars().collect();
    let overflow = (settled.len() + tentative.len()).saturating_sub(room);
    let tentative: String = tentative.iter().skip(overflow.saturating_sub(settled.len())).collect();
    let settled: String = settled.iter().skip(overflow).collect();
    format!("{} {settled}{DIM}{tentative}{RESET}", level_bar(progress))
}

fn level_bar(progress: &Progress) -> String {
    if progress.silent {
        return format!("{DIM}{}{RESET}", "-".repeat(BAR));
    }
    let db = 20.0 * progress.level.max(1e-6).log10();
    let filled =
        (((db - QUIETEST_DB) / -QUIETEST_DB).clamp(0.0, 1.0) * BAR as f32).round() as usize;
    format!("{}{}", "#".repeat(filled), " ".repeat(BAR - filled))
}
