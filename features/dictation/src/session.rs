use crate::agreement::settled_prefix;
use crate::source::SAMPLE_RATE;
use crate::{AudioSource, DictationError, Recognizer, Segment, Vocabulary, punctuation};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DRAIN_EVERY: Duration = Duration::from_millis(50);
/// Shorter than any spoken word, so whatever the recognizer made of it would be invented.
const SHORTEST_SPEECH: usize = SAMPLE_RATE * 3 / 10;
const SILENCE_SPAN: usize = SAMPLE_RATE;
/// Speech this far behind the newest audio has been heard in context; whisper will not reread it
/// differently once the window has to move past it.
const FORCED_SETTLE_DEPTH: Duration = Duration::from_secs(5);
const NANOS_PER_SAMPLE: u64 = 1_000_000_000 / SAMPLE_RATE as u64;
/// A live pass slower than this means a device too slow to keep up while recording, so the take
/// stops decoding live and leaves all of it to the final pass.
const SLOW_PASS: Duration = Duration::from_millis(1500);

pub struct Config {
    pub language: String,
    pub vocabulary: Vocabulary,
    /// How often the words shown while speaking are decoded again.
    pub live_every: Duration,
    /// The most unsettled audio one live pass decodes, so a pass does not grow with the dictation.
    pub live_window: Duration,
    pub pace: Pace,
}

/// What a loaded recognizer has shown of its device, kept across the takes it serves so a slow
/// one is measured once rather than at the start of every take.
#[derive(Clone, Default, Debug)]
pub struct Pace(Arc<PaceState>);

#[derive(Default, Debug)]
struct PaceState {
    slow: AtomicBool,
    warm: AtomicBool,
}

impl Pace {
    pub fn slow(&self) -> bool {
        self.0.slow.load(Ordering::Relaxed)
    }

    pub fn set_slow(&self) {
        self.0.slow.store(true, Ordering::Relaxed);
    }

    /// Whether a pass had run before this one. The first after a load sets the device up and is
    /// slow even on a fast card, so it says nothing about the card.
    fn warm_up(&self) -> bool {
        self.0.warm.swap(true, Ordering::Relaxed)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Progress {
    pub settled: String,
    pub tentative: String,
    pub level: f32,
    /// The last second held only exact zeros.
    pub silent: bool,
    /// Time since the source last delivered a sample, so a stalled stream reads apart from silence.
    pub since_audio: Duration,
    /// A live pass is starting, and no progress comes until it ends.
    pub decoding: bool,
}

/// One dictation, from the first sample recorded to the text it returns.
/// Dropping it cancels it, so the recognizer is never freed on a detached thread.
pub struct Dictation {
    stop: Sender<()>,
    /// `None` once `finish` or `cancel` has joined it.
    worker: Option<JoinHandle<Recording>>,
    abort: Arc<AtomicBool>,
    language: String,
    vocabulary: Vocabulary,
    pace: Pace,
}

/// The recognizer comes back even when recording failed, so the model stays loaded.
struct Recording {
    recognizer: Box<dyn Recognizer>,
    recorded: Result<(Vec<f32>, String), DictationError>,
}

impl Dictation {
    /// `on_progress` runs on the worker thread, and must never wait on the thread that will call
    /// `finish` or `cancel`, which join that worker.
    pub fn start(
        config: Config,
        source: Box<dyn AudioSource>,
        mut recognizer: Box<dyn Recognizer>,
        on_progress: impl Fn(Progress) + Send + 'static,
    ) -> Dictation {
        let abort = Arc::new(AtomicBool::new(false));
        recognizer.abort_on(Arc::clone(&abort));
        let live = Live {
            source,
            recognizer,
            prompt: config.vocabulary.prompt(),
            language: config.language.clone(),
            vocabulary: config.vocabulary.clone(),
            live_every: config.live_every,
            window: samples_in(config.live_window),
            audio: Vec::new(),
            last_heard: Instant::now(),
            decoded: 0,
            last_pass: Instant::now(),
            live_off: config.pace.slow(),
            pace: config.pace.clone(),
            settled_sample: 0,
            settled: String::new(),
            tentative: String::new(),
            latest: None,
        };
        let (stop, stopped) = mpsc::channel();
        let worker = thread::spawn(move || live.run(&stopped, on_progress));
        Dictation {
            stop,
            worker: Some(worker),
            abort,
            language: config.language,
            vocabulary: config.vocabulary,
            pace: config.pace,
        }
    }

    /// Stops recording and decodes the whole recording once, which is what the user gets.
    /// The final pass runs on the calling thread and takes seconds after a long take.
    /// The recognizer is handed back for the next dictation; `None` only if the worker panicked.
    pub fn finish(self) -> (Result<String, DictationError>, Option<Box<dyn Recognizer>>) {
        self.finish_after(|| {})
    }

    /// `finish`, calling `closed` as soon as the source has been let go and before the final
    /// pass, so whatever it sets off cannot reach the recording.
    pub fn finish_after(
        mut self,
        closed: impl FnOnce(),
    ) -> (Result<String, DictationError>, Option<Box<dyn Recognizer>>) {
        let recording = self.stop_recording();
        closed();
        let Recording { mut recognizer, recorded } = match recording {
            Ok(recording) => recording,
            Err(error) => return (Err(error), None),
        };
        let (language, vocabulary) = (&self.language, &self.vocabulary);
        let text = recorded.and_then(|(audio, prompt)| {
            if !worth_decoding(&audio) {
                return Ok(String::new());
            }
            self.pace.warm_up();
            let text = joined(&recognizer.transcribe(&audio, &prompt)?);
            Ok(shaped(&text, language, vocabulary))
        });
        (text, Some(recognizer))
    }

    /// Stops a live pass in progress rather than waiting it out. `None` only if the worker panicked.
    pub fn cancel(mut self) -> Option<Box<dyn Recognizer>> {
        self.abandon()
    }

    fn abandon(&mut self) -> Option<Box<dyn Recognizer>> {
        self.abort.store(true, Ordering::Relaxed);
        let recording = self.stop_recording();
        self.abort.store(false, Ordering::Relaxed);
        recording.ok().map(|recording| recording.recognizer)
    }

    /// Joins the worker, so no live pass still holds the recognizer once this returns.
    /// A panic stays on the worker: a broken dictation must not take the tray down with it.
    fn stop_recording(&mut self) -> Result<Recording, DictationError> {
        let worker = self.worker.take().expect("the worker is joined only once");
        let _ = self.stop.send(());
        worker.join().map_err(|panic| {
            let reason = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            tracing::error!("dictation worker panicked: {reason}");
            DictationError::Recognizer(format!("dictation stopped unexpectedly: {reason}"))
        })
    }
}

impl Drop for Dictation {
    fn drop(&mut self) {
        if self.worker.is_some() {
            self.abandon();
        }
    }
}

struct Live {
    source: Box<dyn AudioSource>,
    recognizer: Box<dyn Recognizer>,
    prompt: String,
    language: String,
    vocabulary: Vocabulary,
    live_every: Duration,
    window: usize,
    audio: Vec<f32>,
    last_heard: Instant,
    /// Samples recorded when the last live pass ran, so a pass never repeats on the same audio.
    decoded: usize,
    last_pass: Instant,
    live_off: bool,
    pace: Pace,
    settled_sample: usize,
    settled: String,
    tentative: String,
    latest: Option<Pass>,
}

struct Pass {
    /// Sample the decoded window began at; segment offsets count from here.
    start: usize,
    length: usize,
    segments: Vec<Segment>,
    /// Leading segments already moved into the settled text.
    settled: usize,
}

impl Live {
    fn run(mut self, stopped: &Receiver<()>, on_progress: impl Fn(Progress)) -> Recording {
        let recorded = self.record(stopped, on_progress);
        Recording {
            recognizer: self.recognizer,
            recorded: recorded.map(|()| (self.audio, self.prompt)),
        }
    }

    fn record(
        &mut self,
        stopped: &Receiver<()>,
        on_progress: impl Fn(Progress),
    ) -> Result<(), DictationError> {
        self.drain()?;
        loop {
            if !self.live_off
                && self.audio.len() > self.decoded
                && self.last_pass.elapsed() >= self.live_every
            {
                self.pass(&on_progress)?;
            }
            // Drained after any pass rather than before, or a long pass would read as a dead
            // microphone.
            self.drain()?;
            on_progress(self.progress());
            if !matches!(stopped.recv_timeout(DRAIN_EVERY), Err(RecvTimeoutError::Timeout)) {
                break;
            }
        }
        self.drain()
    }

    fn drain(&mut self) -> Result<(), DictationError> {
        let before = self.audio.len();
        self.source.drain(&mut self.audio)?;
        if self.audio.len() > before {
            self.last_heard = Instant::now();
        }
        Ok(())
    }

    fn pass(&mut self, on_progress: &impl Fn(Progress)) -> Result<(), DictationError> {
        self.decoded = self.audio.len();
        self.last_pass = Instant::now();
        if self.audio.len() - self.settled_sample > self.window {
            self.force_settle();
        }
        // The cap still applies when the last pass had nothing old enough to force-settle.
        let start = self.settled_sample.max(self.audio.len().saturating_sub(self.window));
        let window = &self.audio[start..];
        if !worth_decoding(window) {
            return Ok(());
        }
        on_progress(Progress { decoding: true, ..self.progress() });
        let warm = self.pace.warm_up();
        let began = Instant::now();
        // Live words are a preview: a failed pass turns them off and leaves the take to the final
        // pass, which decodes everything and is the one allowed to fail it.
        let current = match self.recognizer.transcribe(window, &self.prompt) {
            Ok(current) => current,
            Err(DictationError::Aborted) => return Err(DictationError::Aborted),
            Err(err) => {
                tracing::warn!(%err, "live pass failed, live words off");
                self.live_off = true;
                return Ok(());
            }
        };
        if warm && began.elapsed() > SLOW_PASS {
            tracing::warn!(took = ?began.elapsed(), "live pass too slow, live words off");
            self.pace.set_slow();
            self.live_off = true;
        }
        let previous = match &self.latest {
            Some(pass) if pass.start == start && pass.settled == 0 => &pass.segments[..],
            _ => &[],
        };
        let count = settled_prefix(previous, &current, duration_of(window.len()));
        let mut pass = Pass { start, length: window.len(), segments: current, settled: 0 };
        self.settle(&mut pass, count);
        self.tentative = joined(&pass.segments[pass.settled..]);
        self.latest = Some(pass);
        Ok(())
    }

    /// Settles what the last pass heard well before its end, so the window can move on without
    /// two passes ever having agreed and without dropping a word.
    fn force_settle(&mut self) {
        let Some(mut pass) = self.latest.take() else {
            return;
        };
        let deadline = duration_of(pass.length).saturating_sub(FORCED_SETTLE_DEPTH);
        let old = pass.segments[pass.settled..].iter().take_while(|s| s.end <= deadline).count();
        let through = pass.settled + old;
        self.settle(&mut pass, through);
        // The next window may be skipped as silence, which would leave these words shown twice.
        self.tentative = joined(&pass.segments[pass.settled..]);
        self.latest = Some(pass);
    }

    fn settle(&mut self, pass: &mut Pass, through: usize) {
        if through <= pass.settled {
            return;
        }
        for segment in &pass.segments[pass.settled..through] {
            append(&mut self.settled, segment.text.trim());
        }
        let end = samples_in(pass.segments[through - 1].end).min(pass.length);
        self.settled_sample = self.settled_sample.max(pass.start + end);
        pass.settled = through;
    }

    fn progress(&self) -> Progress {
        let tail = self.audio.len().checked_sub(SILENCE_SPAN).map(|from| &self.audio[from..]);
        let shape = |text: &str| shaped(text, &self.language, &self.vocabulary);
        let settled = shape(&self.settled);
        let mut whole = self.settled.clone();
        append(&mut whole, &self.tentative);
        // Shaping both together keeps a command spanning the join reading as it will in the end.
        let tentative = match shape(&whole).strip_prefix(settled.as_str()) {
            Some(rest) => rest.trim_start().to_owned(),
            None => shape(&self.tentative),
        };
        Progress {
            settled,
            tentative,
            level: self.source.level(),
            silent: tail.is_some_and(|tail| tail.iter().all(|s| *s == 0.0)),
            since_audio: self.last_heard.elapsed(),
            decoding: false,
        }
    }
}

fn shaped(text: &str, language: &str, vocabulary: &Vocabulary) -> String {
    vocabulary.correct(&punctuation::apply(text, language))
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
