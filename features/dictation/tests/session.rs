use dictation::{
    AudioSource, Config, Dictation, DictationError, Engine, Pace, Progress, Recognizer, Segment,
    Vocabulary,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATE: usize = 16_000;

fn tone(seconds: f32) -> Vec<f32> {
    (0..(seconds * RATE as f32) as usize)
        .map(|i| 0.3 * (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin())
        .collect()
}

/// Hands over one chunk per drain, as fast as the session asks, so no test waits on real time.
struct Chunks(VecDeque<Vec<f32>>);

impl AudioSource for Chunks {
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError> {
        if let Some(chunk) = self.0.pop_front() {
            into.extend(chunk);
        }
        Ok(())
    }

    fn level(&self) -> f32 {
        0.5
    }
}

fn chunks(parts: Vec<Vec<f32>>) -> Box<dyn AudioSource> {
    Box::new(Chunks(parts.into()))
}

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<(usize, String)>>>);

impl Calls {
    fn lengths(&self) -> Vec<usize> {
        self.0.lock().unwrap().iter().map(|(length, _)| *length).collect()
    }

    fn prompts(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|(_, prompt)| prompt.clone()).collect()
    }
}

/// Answers call `n` with `script[n]`, and with a text no other pass repeats once the script runs out.
struct Scripted {
    script: Vec<Vec<Segment>>,
    calls: Calls,
}

impl Recognizer for Scripted {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError> {
        let mut calls = self.calls.0.lock().unwrap();
        calls.push((audio.len(), prompt.to_owned()));
        let n = calls.len() - 1;
        Ok(self
            .script
            .get(n)
            .cloned()
            .unwrap_or_else(|| vec![segment(&format!("pass {n}"), 0, 1000)]))
    }
}

fn scripted(script: Vec<Vec<Segment>>) -> (Box<dyn Recognizer>, Calls) {
    let calls = Calls::default();
    (Box::new(Scripted { script, calls: calls.clone() }), calls)
}

fn segment(text: &str, start_ms: u64, end_ms: u64) -> Segment {
    Segment {
        text: text.into(),
        start: Duration::from_millis(start_ms),
        end: Duration::from_millis(end_ms),
    }
}

fn config(live_every: Duration) -> Config {
    Config {
        language: "es".into(),
        vocabulary: Vocabulary::default(),
        live_every,
        live_window: Duration::from_secs(25),
        pace: Pace::default(),
    }
}

const NEVER: Duration = Duration::from_secs(3600);

fn start(
    config: Config,
    source: Box<dyn AudioSource>,
    recognizer: Box<dyn Recognizer>,
) -> (Dictation, Receiver<Progress>) {
    let (sender, progress) = mpsc::channel();
    let dictation = Dictation::start(config, source, recognizer, move |p| {
        let _ = sender.send(p);
    });
    (dictation, progress)
}

fn wait_for(progress: &Receiver<Progress>, mut done: impl FnMut(&Progress) -> bool) -> Progress {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let p = progress.recv_timeout(left).expect("the awaited progress never came");
        if done(&p) {
            return p;
        }
    }
}

#[test]
fn live_passes_settle_what_two_passes_agree_on() {
    let (recognizer, _) = scripted(vec![
        vec![segment(" hola a todos", 0, 1000), segment(" esto", 1000, 3000)],
        vec![segment(" hola a todos", 0, 1000), segment(" esto es una", 1000, 3000)],
    ]);
    let source = chunks(vec![tone(5.0), tone(0.5)]);
    let (dictation, progress) = start(config(Duration::ZERO), source, recognizer);

    let p = wait_for(&progress, |p| !p.settled.is_empty());
    assert_eq!(p.settled, "hola a todos");
    assert_eq!(p.tentative, "esto es una");
    dictation.cancel();
}

/// Each second of audio holds one constant value naming the word spoken in it, so a recognizer
/// can tell which absolute second it hears whatever window it is handed.
fn numbered_seconds(count: usize) -> Vec<Vec<f32>> {
    (0..count).map(|k| vec![(k + 1) as f32 / 100.0; RATE]).collect()
}

/// Reads back the word of every whole second, writing it in a different case on alternate passes
/// so no two passes ever agree.
struct Reader(Calls);

impl Recognizer for Reader {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError> {
        let mut calls = self.0.0.lock().unwrap();
        calls.push((audio.len(), prompt.to_owned()));
        let odd = calls.len() % 2 == 1;
        Ok(audio
            .as_chunks::<RATE>()
            .0
            .iter()
            .enumerate()
            .map(|(i, second)| {
                let k = (second[0] * 100.0).round() as usize - 1;
                let word = if odd { format!("W{k}") } else { format!("w{k}") };
                segment(&word, i as u64 * 1000, (i as u64 + 1) * 1000)
            })
            .collect())
    }
}

#[test]
fn the_live_window_stays_bounded() {
    let calls = Calls::default();
    let source = chunks(numbered_seconds(60));
    let (dictation, progress) =
        start(config(Duration::ZERO), source, Box::new(Reader(calls.clone())));

    let last = wait_for(&progress, |p| p.tentative.to_lowercase().contains("w59"));
    dictation.cancel();

    let lengths = calls.lengths();
    assert_eq!(lengths.len(), 60);
    assert!(lengths.iter().all(|length| *length <= 400_000), "{lengths:?}");
    let mut text = last.settled.to_lowercase();
    text.push(' ');
    text.push_str(&last.tentative.to_lowercase());
    let words: Vec<String> = (0..60).map(|k| format!("w{k}")).collect();
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), words);
}

#[test]
fn live_words_are_shaped_like_the_final_text() {
    let (recognizer, _) = scripted(vec![vec![segment(" hola, coma, caverna", 0, 2000)]]);
    let config = Config {
        vocabulary: Vocabulary {
            words: vec![],
            replacements: vec![("caverna".into(), "Kavverna".into())],
        },
        ..config(Duration::ZERO)
    };
    let (dictation, progress) = start(config, chunks(vec![tone(3.0)]), recognizer);

    let p = wait_for(&progress, |p| !p.tentative.is_empty());
    assert_eq!(p.tentative, "hola, Kavverna");
    dictation.cancel();
}

#[test]
fn silence_and_short_audio_skip_the_recognizer() {
    let (recognizer, calls) = scripted(vec![]);
    let (dictation, _progress) = start(config(Duration::ZERO), chunks(vec![tone(0.2)]), recognizer);
    assert_eq!(dictation.finish().0.unwrap(), "");
    assert!(calls.lengths().is_empty());

    let (recognizer, calls) = scripted(vec![]);
    let zeros = chunks(vec![vec![0.0; 3 * RATE]]);
    let (dictation, progress) = start(config(Duration::ZERO), zeros, recognizer);
    wait_for(&progress, |p| p.silent);
    assert_eq!(dictation.finish().0.unwrap(), "");
    assert!(calls.lengths().is_empty());
}

#[test]
fn finish_decodes_everything_once_and_shapes_it() {
    let (recognizer, calls) = scripted(vec![vec![
        segment(" sobre caverna, coma,", 0, 2000),
        segment(" y pywire. Punto.", 2000, 4000),
    ]]);
    let vocabulary = Vocabulary {
        words: vec!["Kavverna".into(), "PipeWire".into()],
        replacements: vec![
            ("caverna".into(), "Kavverna".into()),
            ("pywire".into(), "PipeWire".into()),
        ],
    };
    let config = Config { vocabulary, ..config(NEVER) };
    let (dictation, _progress) = start(config, chunks(vec![tone(4.0)]), recognizer);

    assert_eq!(dictation.finish().0.unwrap(), "sobre Kavverna, y PipeWire.");
    assert_eq!(calls.lengths(), vec![4 * RATE]);
    assert_eq!(calls.prompts(), vec!["Kavverna, PipeWire.".to_owned()]);
}

#[test]
fn cancel_returns_without_a_final_pass() {
    let (recognizer, calls) = scripted(vec![]);
    let (dictation, _progress) = start(config(NEVER), chunks(vec![tone(4.0)]), recognizer);
    assert!(dictation.cancel().is_some());
    assert!(calls.lengths().is_empty());
}

#[test]
fn the_recognizer_finish_returns_serves_the_next_dictation() {
    let (recognizer, calls) = scripted(vec![]);
    let (first, _progress) = start(config(NEVER), chunks(vec![tone(2.0)]), recognizer);
    let (text, recognizer) = first.finish();
    assert_eq!(text.unwrap(), "pass 0");

    let (second, _progress) =
        start(config(NEVER), chunks(vec![tone(2.0)]), recognizer.expect("handed back"));
    let (text, recognizer) = second.finish();
    assert_eq!(text.unwrap(), "pass 1", "the call count carried over");
    assert!(recognizer.is_some());
    assert_eq!(calls.lengths().len(), 2);
}

/// Fails every live pass, so the recording ends in an error.
struct Failing;

impl Recognizer for Failing {
    fn transcribe(&mut self, _: &[f32], _: &str) -> Result<Vec<Segment>, DictationError> {
        Err(DictationError::Recognizer("broken".into()))
    }
}

#[test]
fn a_failed_recording_still_hands_the_recognizer_back() {
    let (dictation, _progress) =
        start(config(Duration::ZERO), chunks(vec![tone(2.0)]), Box::new(Failing));
    let (text, recognizer) = dictation.finish();
    assert!(text.is_err());
    assert!(recognizer.is_some());
}

/// Panics on its first pass, as a broken recognizer would, after saying it got there.
struct Panicking(mpsc::Sender<()>);

impl Recognizer for Panicking {
    fn transcribe(&mut self, _: &[f32], _: &str) -> Result<Vec<Segment>, DictationError> {
        let _ = self.0.send(());
        panic!("recognizer panicked");
    }
}

/// Starts a dictation whose worker has already panicked by the time this returns.
fn panicked() -> Dictation {
    let (entered, reached) = mpsc::channel();
    let source = chunks(vec![tone(2.0)]);
    let (dictation, _progress) =
        start(config(Duration::ZERO), source, Box::new(Panicking(entered)));
    reached.recv_timeout(Duration::from_secs(30)).expect("no live pass ran");
    dictation
}

#[test]
fn a_panicking_worker_is_reported_rather_than_raised() {
    let (text, recognizer) = panicked().finish();
    assert!(matches!(text, Err(DictationError::Recognizer(_))), "{text:?}");
    assert!(recognizer.is_none());
    assert!(panicked().cancel().is_none());
}

#[test]
fn an_engine_loads_once_across_two_dictations() {
    let loads = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&loads);
    let mut engine = Engine::new(
        move || {
            *counted.lock().unwrap() += 1;
            Ok(scripted(vec![]).0)
        },
        Engine::IDLE,
    );
    for _ in 0..2 {
        let recognizer = engine.take().unwrap();
        let (dictation, _progress) = start(config(NEVER), chunks(vec![tone(2.0)]), recognizer);
        let (text, recognizer) = dictation.finish();
        text.unwrap();
        engine.give_back(recognizer, Instant::now());
    }
    assert_eq!(*loads.lock().unwrap(), 1);
}

#[test]
fn words_force_settled_before_a_silence_are_not_also_shown_as_tentative() {
    let (recognizer, _) = scripted(vec![vec![segment(" hola", 0, 4000)]]);
    let mut first = tone(5.0);
    first.extend(vec![0.0; 21 * RATE]);
    let source = chunks(vec![first, vec![0.0; RATE]]);
    let (dictation, progress) = start(config(Duration::ZERO), source, recognizer);

    let p = wait_for(&progress, |p| !p.settled.is_empty());
    assert_eq!(p.settled, "hola");
    assert_eq!(p.tentative, "");
    dictation.cancel();
}

/// Hands over 50 ms on every drain, forever, as a working microphone does.
struct Steady;

impl AudioSource for Steady {
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError> {
        into.extend(tone(0.05));
        Ok(())
    }

    fn level(&self) -> f32 {
        0.5
    }
}

#[test]
fn a_source_that_stops_delivering_reads_as_stalled() {
    let (recognizer, _) = scripted(vec![]);
    let (dictation, progress) = start(config(NEVER), chunks(vec![tone(1.0)]), recognizer);
    let p = wait_for(&progress, |p| p.since_audio >= Duration::from_millis(300));
    assert!(!p.silent, "a stall is not the noise gate's silence");
    dictation.cancel();

    let (recognizer, _) = scripted(vec![]);
    let (dictation, progress) = start(config(NEVER), Box::new(Steady), recognizer);
    for _ in 0..10 {
        let p = progress.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(p.since_audio < Duration::from_millis(250), "{:?}", p.since_audio);
    }
    dictation.cancel();
}

/// Holds its first pass until the session raises the abort flag, as a long whisper pass would.
struct Slow {
    abort: Arc<AtomicBool>,
    held: bool,
    entered: mpsc::Sender<()>,
    dropped: Arc<AtomicBool>,
}

impl Recognizer for Slow {
    fn abort_on(&mut self, flag: Arc<AtomicBool>) {
        self.abort = flag;
    }

    fn transcribe(&mut self, _: &[f32], _: &str) -> Result<Vec<Segment>, DictationError> {
        if self.abort.load(Ordering::Relaxed) {
            return Err(DictationError::Aborted);
        }
        if !self.held {
            return Ok(vec![segment(" oído", 0, 1000)]);
        }
        self.held = false;
        let _ = self.entered.send(());
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.abort.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(DictationError::Aborted)
    }
}

impl Drop for Slow {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

/// A dictation whose worker is inside a pass that only an abort ends.
fn in_a_long_pass() -> (Dictation, Arc<AtomicBool>) {
    let (entered, reached) = mpsc::channel();
    let dropped = Arc::new(AtomicBool::new(false));
    let slow = Slow { abort: Arc::default(), held: true, entered, dropped: Arc::clone(&dropped) };
    let (dictation, _progress) =
        start(config(Duration::ZERO), chunks(vec![tone(2.0)]), Box::new(slow));
    reached.recv_timeout(Duration::from_secs(30)).expect("no live pass ran");
    (dictation, dropped)
}

#[test]
fn cancel_stops_a_long_pass_and_the_next_dictation_is_not_aborted() {
    let (dictation, _) = in_a_long_pass();
    let began = Instant::now();
    let mut recognizer = dictation.cancel().expect("handed back");
    assert!(began.elapsed() < Duration::from_secs(2), "cancel waited {:?}", began.elapsed());

    let direct = recognizer.transcribe(&tone(1.0), "");
    assert!(direct.is_ok(), "the flag was left raised: {direct:?}");

    let (next, _progress) = start(config(NEVER), chunks(vec![tone(2.0)]), recognizer);
    assert_eq!(next.finish().0.unwrap(), "oído");
}

#[test]
fn dropping_a_dictation_stops_and_joins_its_worker() {
    let (dictation, dropped) = in_a_long_pass();
    let began = Instant::now();
    drop(dictation);
    assert!(began.elapsed() < Duration::from_secs(2), "drop waited {:?}", began.elapsed());
    assert!(dropped.load(Ordering::SeqCst), "the recognizer outlived its dictation");
}

/// Fails on the first drain, as a microphone that vanished between opening and starting would.
struct Unplugged;

impl AudioSource for Unplugged {
    fn drain(&mut self, _: &mut Vec<f32>) -> Result<(), DictationError> {
        Err(DictationError::Source("unplugged".into()))
    }

    fn level(&self) -> f32 {
        0.0
    }
}

#[test]
fn a_source_failing_at_once_still_hands_the_recognizer_back() {
    let (recognizer, _) = scripted(vec![]);
    let (dictation, _progress) = start(config(NEVER), Box::new(Unplugged), recognizer);
    let (text, recognizer) = dictation.finish();
    assert!(matches!(text, Err(DictationError::Source(_))), "{text:?}");
    assert!(recognizer.is_some());
}

/// Takes longer than a live pass may on every call, as whisper does on a weak device.
struct Sluggish(Calls);

impl Recognizer for Sluggish {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError> {
        self.0.0.lock().unwrap().push((audio.len(), prompt.to_owned()));
        std::thread::sleep(Duration::from_millis(1600));
        Ok(vec![segment(" despacio", 0, 1000)])
    }
}

/// Counts the live passes a dictation runs before it is cancelled, after enough progress that a
/// further pass would have started.
fn live_passes(pace: &Pace, calls: &Calls) -> usize {
    let config = Config { pace: pace.clone(), ..config(Duration::ZERO) };
    let (dictation, progress) = start(config, Box::new(Steady), Box::new(Sluggish(calls.clone())));
    let mut passes = 0;
    for _ in 0..40 {
        let p = progress.recv_timeout(Duration::from_secs(30)).unwrap();
        passes += usize::from(p.decoding);
        if !p.decoding {
            assert!(p.since_audio < Duration::from_millis(250), "{:?}", p.since_audio);
        }
    }
    dictation.cancel();
    passes
}

#[test]
fn a_slow_live_pass_turns_live_passes_off() {
    let (pace, calls) = (Pace::default(), Calls::default());
    // The first pass after a load sets the device up, so only the second is held against it.
    assert_eq!(live_passes(&pace, &calls), 2);
    assert!(pace.slow());
    assert_eq!(live_passes(&pace, &calls), 0, "the next take measured the device again");
    assert_eq!(calls.lengths().len(), 2);
}

/// Fails its first call, as whisper's `failed to encode` on the integrated card did.
struct FailsOnce(Calls);

impl Recognizer for FailsOnce {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError> {
        let mut calls = self.0.0.lock().unwrap();
        calls.push((audio.len(), prompt.to_owned()));
        if calls.len() == 1 {
            return Err(DictationError::Recognizer("failed to encode".into()));
        }
        Ok(vec![segment(" todo oído", 0, 1000)])
    }
}

#[test]
fn a_failed_live_pass_still_yields_the_final_text() {
    let calls = Calls::default();
    let (dictation, progress) =
        start(config(Duration::ZERO), Box::new(Steady), Box::new(FailsOnce(calls.clone())));
    wait_for(&progress, |p| p.decoding);
    for _ in 0..10 {
        let p = progress.recv_timeout(Duration::from_secs(30)).expect("the worker went quiet");
        assert!(!p.decoding, "live passes went on after a failure");
    }
    assert_eq!(dictation.finish().0.unwrap(), "todo oído");
    assert_eq!(calls.lengths().len(), 2);
}

#[test]
fn a_fast_recognizer_keeps_passing_live() {
    let (recognizer, calls) = scripted(vec![]);
    let (dictation, progress) = start(config(Duration::ZERO), Box::new(Steady), recognizer);
    let mut passes = 0;
    wait_for(&progress, |p| {
        passes += usize::from(p.decoding);
        passes >= 3
    });
    dictation.cancel();
    assert!(calls.lengths().len() >= 3);
}

/// Says when it is dropped, which for a microphone is when it leaves the graph.
struct Closing(Arc<AtomicBool>);

impl AudioSource for Closing {
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError> {
        into.extend(tone(0.5));
        Ok(())
    }

    fn level(&self) -> f32 {
        0.5
    }
}

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn finish_lets_the_source_go_before_saying_it_has_and_before_the_final_pass() {
    let closed = Arc::new(AtomicBool::new(false));
    let (recognizer, calls) = scripted(vec![vec![segment("hola", 0, 500)]]);
    let source = Box::new(Closing(Arc::clone(&closed)));
    let (dictation, progress) = start(config(Duration::from_secs(3600)), source, recognizer);
    wait_for(&progress, |p| p.since_audio < Duration::from_millis(100));

    let mut told = None;
    let (text, _) = dictation.finish_after(|| {
        told = Some((closed.load(Ordering::SeqCst), calls.lengths().len()));
    });

    assert_eq!(told, Some((true, 0)), "told before the source closed or after the final pass");
    assert!(!text.unwrap().is_empty());
    assert_eq!(calls.lengths().len(), 1);
}
