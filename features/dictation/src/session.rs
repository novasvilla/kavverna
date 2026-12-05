use crate::agreement::settled_prefix;
use crate::source::SAMPLE_RATE;
use crate::{AudioSource, DictationError, Recognizer, Segment, Vocabulary, punctuation};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DRAIN_EVERY: Duration = Duration::from_millis(50);
/// Shorter than any spoken word, so whatever the recognizer made of it would be invented.
const SHORTEST_SPEECH: usize = SAMPLE_RATE * 3 / 10;
const SILENCE_SPAN: usize = SAMPLE_RATE;
const NANOS_PER_SAMPLE: u64 = 1_000_000_000 / SAMPLE_RATE as u64;

pub struct Config {
    pub language: String,
    pub vocabulary: Vocabulary,
    /// How often the words shown while speaking are decoded again.
    pub live_every: Duration,
    /// The most unsettled audio one live pass decodes, so a pass does not grow with the dictation.
    pub live_window: Duration,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Progress {
    pub settled: String,
    pub tentative: String,
    pub level: f32,
    /// The last second held only exact zeros.
    pub silent: bool,
}

/// One dictation, from the first sample recorded to the text it returns.
pub struct Dictation {
    stop: Sender<()>,
    worker: JoinHandle<Result<Recording, DictationError>>,
    language: String,
    vocabulary: Vocabulary,
}

struct Recording {
    audio: Vec<f32>,
    recognizer: Box<dyn Recognizer>,
    prompt: String,
}

impl Dictation {
    pub fn start(
        config: Config,
        mut source: Box<dyn AudioSource>,
        recognizer: Box<dyn Recognizer>,
        on_progress: impl Fn(Progress) + Send + 'static,
    ) -> Result<Dictation, DictationError> {
        let mut audio = Vec::new();
        source.drain(&mut audio)?;
        let live = Live {
            source,
            recognizer,
            prompt: config.vocabulary.prompt(),
            live_every: config.live_every,
            window: samples_in(config.live_window),
            audio,
            decoded: 0,
            last_pass: Instant::now(),
            settled_sample: 0,
            settled: String::new(),
            tentative: String::new(),
            previous: Vec::new(),
            previous_start: None,
        };
        let (stop, stopped) = mpsc::channel();
        let worker = thread::spawn(move || live.run(&stopped, on_progress));
        Ok(Dictation { stop, worker, language: config.language, vocabulary: config.vocabulary })
    }

    /// Stops recording and decodes the whole recording once, which is what the user gets.
    pub fn finish(self) -> Result<String, DictationError> {
        let Dictation { stop, worker, language, vocabulary } = self;
        let Recording { audio, mut recognizer, prompt } = stop_recording(&stop, worker)?;
        if !worth_decoding(&audio) {
            return Ok(String::new());
        }
        let text = joined(&recognizer.transcribe(&audio, &prompt)?);
        Ok(vocabulary.correct(&punctuation::apply(&text, &language)))
    }

    pub fn cancel(self) {
        let _ = stop_recording(&self.stop, self.worker);
    }
}

/// Joins the worker, so no live pass still holds the recognizer once this returns.
fn stop_recording(
    stop: &Sender<()>,
    worker: JoinHandle<Result<Recording, DictationError>>,
) -> Result<Recording, DictationError> {
    let _ = stop.send(());
    worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

struct Live {
    source: Box<dyn AudioSource>,
    recognizer: Box<dyn Recognizer>,
    prompt: String,
    live_every: Duration,
    window: usize,
    audio: Vec<f32>,
    /// Samples recorded when the last live pass ran, so a pass never repeats on the same audio.
    decoded: usize,
    last_pass: Instant,
    settled_sample: usize,
    settled: String,
    tentative: String,
    previous: Vec<Segment>,
    /// Where `previous` was decoded from. Offsets from another start do not line up with it.
    previous_start: Option<usize>,
}

impl Live {
    fn run(
        mut self,
        stopped: &Receiver<()>,
        on_progress: impl Fn(Progress),
    ) -> Result<Recording, DictationError> {
        loop {
            if self.audio.len() > self.decoded && self.last_pass.elapsed() >= self.live_every {
                self.pass()?;
            }
            on_progress(self.progress());
            match stopped.recv_timeout(DRAIN_EVERY) {
                Err(RecvTimeoutError::Timeout) => self.source.drain(&mut self.audio)?,
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.source.drain(&mut self.audio)?;
        Ok(Recording { audio: self.audio, recognizer: self.recognizer, prompt: self.prompt })
    }

    fn pass(&mut self) -> Result<(), DictationError> {
        self.decoded = self.audio.len();
        self.last_pass = Instant::now();
        let start = self.settled_sample.max(self.audio.len().saturating_sub(self.window));
        let window = &self.audio[start..];
        if !worth_decoding(window) {
            return Ok(());
        }
        let current = self.recognizer.transcribe(window, &self.prompt)?;
        let previous = if self.previous_start == Some(start) { &self.previous[..] } else { &[] };
        let count = settled_prefix(previous, &current, duration_of(window.len()));
        self.tentative = joined(&current[count..]);
        if count == 0 {
            self.previous = current;
            self.previous_start = Some(start);
            return Ok(());
        }
        for segment in &current[..count] {
            append(&mut self.settled, segment.text.trim());
        }
        self.settled_sample = start + samples_in(current[count - 1].end).min(window.len());
        self.previous.clear();
        self.previous_start = None;
        Ok(())
    }

    fn progress(&self) -> Progress {
        let tail = self.audio.len().checked_sub(SILENCE_SPAN).map(|from| &self.audio[from..]);
        Progress {
            settled: self.settled.clone(),
            tentative: self.tentative.clone(),
            level: self.source.level(),
            silent: tail.is_some_and(|tail| tail.iter().all(|s| *s == 0.0)),
        }
    }
}

fn worth_decoding(audio: &[f32]) -> bool {
    audio.len() >= SHORTEST_SPEECH && audio.iter().any(|s| *s != 0.0)
}

fn joined(segments: &[Segment]) -> String {
    segments.iter().fold(String::new(), |mut text, segment| {
        append(&mut text, segment.text.trim());
        text
    })
}

fn append(text: &mut String, words: &str) {
    if words.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(words);
}

fn duration_of(samples: usize) -> Duration {
    Duration::from_nanos(samples as u64 * NANOS_PER_SAMPLE)
}

fn samples_in(duration: Duration) -> usize {
    (duration.as_nanos() / u128::from(NANOS_PER_SAMPLE)) as usize
}
