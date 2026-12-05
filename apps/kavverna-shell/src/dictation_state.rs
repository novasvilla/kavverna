use crate::dictation_delivery::{Delivered, Delivery};
use crate::settings;
use dictation::{
    Config, Device, Dictation, DictationError, Engine, Microphone, Progress, Recognizer,
    Vocabulary, WhisperRecognizer,
};
use feature_catalog::Feature;
use kde_bridge::windows::WindowRef;
use preferences::Preferences;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
/// A press released sooner than this was a tap, and the dictation runs until the next press.
const TAP: Duration = Duration::from_millis(350);
/// A slow live pass delays progress without losing audio, so only audio itself going quiet, or
/// progress gone for far longer than any pass, means the microphone failed.
const NO_AUDIO: Duration = Duration::from_secs(2);
/// A drain error ends the session's progress altogether.
const NO_PROGRESS: Duration = Duration::from_secs(5);
const SHOWN: Duration = Duration::from_millis(900);
const SHOWN_LONGER: Duration = Duration::from_secs(3);
const LIVE_EVERY: Duration = Duration::from_millis(500);
const LIVE_WINDOW: Duration = Duration::from_secs(25);

const DEFAULT_MODEL: &str = "ggml-large-v3-turbo.bin";
const VAD_MODEL: &str = "ggml-silero-v5.1.2.bin";
const DEFAULT_WORDS: [&str; 8] =
    ["Kavverna", "PipeWire", "KDE", "Claude Code", "cargo", "pactl", "GitHub", "pull request"];
const DEFAULT_REPLACEMENTS: [(&str, &str); 4] =
    [("caverna", "Kavverna"), ("pywire", "PipeWire"), ("piwire", "PipeWire"), ("pact1", "pactl")];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Off,
    Idle,
    Loading,
    Listening,
    Thinking,
    Pasted,
    Copied,
    NoModel,
    Failed,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Snapshot {
    pub phase: Phase,
    pub settled: String,
    pub tentative: String,
    pub level: f32,
    pub silent: bool,
    pub elapsed: Duration,
    /// The screen the pill shows on. Empty until dictation knows which window it serves.
    pub output: String,
}

pub enum Command {
    KeyPressed,
    KeyReleased,
    Cancel,
}

enum Event {
    /// Stamped when sent: a tap released while the model loads is handled seconds later.
    Command(Command, Instant),
    Progress(Progress),
}

static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);
static EVENTS: Mutex<Option<Sender<Event>>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Snapshot>> {
    SNAPSHOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn get() -> Snapshot {
    lock().clone().unwrap_or_default()
}

pub fn send(command: Command) -> bool {
    let events = EVENTS.lock().ok().and_then(|held| held.clone());
    match events {
        Some(events) => events.send(Event::Command(command, Instant::now())).is_ok(),
        None => {
            tracing::warn!("dictation is not running, key dropped");
            false
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Start,
    Finish,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Held {
    Up,
    Down(Instant),
    /// Tapped: recording until the next press.
    Latched,
    Finishing,
}

/// Hold the key to talk, or tap it to start and tap again to stop.
#[derive(Debug)]
pub struct Trigger {
    held: Held,
}

impl Default for Trigger {
    fn default() -> Self {
        Self { held: Held::Up }
    }
}

impl Trigger {
    pub fn pressed(&mut self, now: Instant) -> Action {
        match self.held {
            Held::Up => {
                self.held = Held::Down(now);
                Action::Start
            }
            Held::Latched => {
                self.held = Held::Finishing;
                Action::Finish
            }
            // The key repeats while held.
            Held::Down(_) | Held::Finishing => Action::Nothing,
        }
    }

    pub fn released(&mut self, now: Instant) -> Action {
        match self.held {
            Held::Down(since) if now.duration_since(since) < TAP => {
                self.held = Held::Latched;
                Action::Nothing
            }
            Held::Down(_) => {
                self.held = Held::Finishing;
                Action::Finish
            }
            Held::Up | Held::Latched | Held::Finishing => Action::Nothing,
        }
    }

    /// The dictation is over, whichever way it ended, and the next press starts another.
    pub fn done(&mut self) {
        self.held = Held::Up;
    }
}

/// Starts and stops with its setting. While off it holds nothing, so the model leaves video
/// memory.
pub fn run(on_change: impl Fn()) {
    let (events_out, events) = channel();
    if let Ok(mut held) = EVENTS.lock() {
        *held = Some(events_out.clone());
    }
    let mut on: Option<On> = None;
    let mut seen: Option<u64> = None;
    let mut wanted = false;

    loop {
        let generation = settings::generation();
        if seen != Some(generation) {
            seen = Some(generation);
            wanted = settings::read(enabled_in);
        }
        match (wanted, on.is_some()) {
            (true, false) => {
                on = Some(On::new(events_out.clone()));
                publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, &on_change);
                tracing::info!("dictation is ready");
            }
            (false, true) => {
                on = None;
                publish(Snapshot::default(), &on_change);
                tracing::info!("dictation stopped");
            }
            _ => {}
        }

        let event = match events.recv_timeout(TICK) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(on) = on.as_mut() {
            if let Some(event) = event {
                on.handle(event, &events, &on_change);
            }
            on.tick(Instant::now(), &on_change);
        }
    }
}

fn publish(snapshot: Snapshot, on_change: &dyn Fn()) {
    *lock() = Some(snapshot);
    on_change();
}

fn enabled_in(prefs: &Preferences) -> bool {
    settings::is_installed_in(prefs, Feature::Dictation)
        && prefs.bool(settings::DICTATION_ENABLED, settings::DICTATION_ENABLED_DEFAULT)
}

/// What a recognizer is loaded for. A change to any of it means loading another.
#[derive(Clone, PartialEq, Debug)]
struct Choice {
    model: PathBuf,
    vad: Option<PathBuf>,
    device: Device,
    language: String,
}

struct Taking {
    dictation: Dictation,
    started: Instant,
    progressed: Instant,
    since_audio: Duration,
}

fn stalled(since_audio: Duration, since_progress: Duration) -> bool {
    since_audio > NO_AUDIO || since_progress >= NO_PROGRESS
}

struct On {
    events: Sender<Event>,
    trigger: Trigger,
    taking: Option<Taking>,
    engine: Option<(Choice, Engine)>,
    delivery: Delivery,
    /// Where the person was typing when the dictation started, so the text lands there.
    target: Option<WindowRef>,
    /// Finding the main card wakes every graphics driver, so it is asked once.
    main_device: Option<Device>,
    shown_until: Option<Instant>,
}

impl On {
    fn new(events: Sender<Event>) -> Self {
        Self {
            events,
            trigger: Trigger::default(),
            taking: None,
            engine: None,
            delivery: Delivery::default(),
            target: None,
            main_device: None,
            shown_until: None,
        }
    }

    fn handle(&mut self, event: Event, events: &Receiver<Event>, on_change: &dyn Fn()) {
        match event {
            Event::Progress(progress) => {
                let now = Instant::now();
                let Some(taking) = self.taking.as_mut() else {
                    return;
                };
                taking.progressed = now;
                taking.since_audio = progress.since_audio;
                publish(
                    Snapshot {
                        phase: Phase::Listening,
                        settled: progress.settled,
                        tentative: progress.tentative,
                        level: progress.level,
                        silent: progress.silent,
                        elapsed: now.duration_since(taking.started),
                        output: output_of(self.target.as_ref()),
                    },
                    on_change,
                );
            }
            Event::Command(Command::KeyPressed, at) => match self.trigger.pressed(at) {
                Action::Start => self.start(on_change),
                Action::Finish => self.finish(events, on_change),
                Action::Nothing => {}
            },
            Event::Command(Command::KeyReleased, at) => {
                if self.trigger.released(at) == Action::Finish {
                    self.finish(events, on_change);
                }
            }
            Event::Command(Command::Cancel, _) => self.cancel(on_change),
        }
    }

    fn tick(&mut self, now: Instant, on_change: &dyn Fn()) {
        if self.taking.as_ref().is_some_and(|taking| {
            stalled(taking.since_audio, now.duration_since(taking.progressed))
        }) {
            tracing::error!("the dictation stopped hearing the microphone");
            self.cancel(on_change);
            self.show(Phase::Failed, SHOWN_LONGER, on_change);
        }
        if self.shown_until.is_some_and(|until| now >= until) {
            self.shown_until = None;
            publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, on_change);
        }
        if let Some((_, engine)) = self.engine.as_mut()
            && self.taking.is_none()
            && engine.unload_if_idle(now)
        {
            tracing::info!("the speech model was unloaded after sitting idle");
        }
    }

    fn show(&mut self, phase: Phase, for_how_long: Duration, on_change: &dyn Fn()) {
        self.shown_until = Some(Instant::now() + for_how_long);
        publish(Snapshot { phase, ..get() }, on_change);
    }

    /// The microphone opens first and the model loads behind it, so the first words are kept
    /// while it loads and while KWin says which window to paste into.
    fn start(&mut self, on_change: &dyn Fn()) {
        self.shown_until = None;
        let Some(choice) = self.choice() else {
            tracing::warn!("no speech model in {}", models_dir().display());
            self.trigger.done();
            self.show(Phase::NoModel, SHOWN_LONGER, on_change);
            return;
        };
        let microphone = match Microphone::open(None) {
            Ok(microphone) => microphone,
            Err(err) => return self.failed(&err, on_change),
        };
        // Known before the pill shows: it picks its screen once, as it appears.
        self.target = self.delivery.active_window();
        let output = output_of(self.target.as_ref());
        publish(
            Snapshot { phase: Phase::Loading, output: output.clone(), ..Snapshot::default() },
            on_change,
        );
        publish(Snapshot { phase: Phase::Listening, output, ..Snapshot::default() }, on_change);
        let language = choice.language.clone();
        let recognizer = match self.engine_for(choice).take() {
            Ok(recognizer) => recognizer,
            Err(err) => return self.failed(&err, on_change),
        };
        let config = Config {
            language,
            vocabulary: settings::read(vocabulary_in),
            live_every: LIVE_EVERY,
            live_window: LIVE_WINDOW,
        };
        let events = self.events.clone();
        let dictation = Dictation::start(config, Box::new(microphone), recognizer, move |p| {
            let _ = events.send(Event::Progress(p));
        });
        let now = Instant::now();
        self.taking =
            Some(Taking { dictation, started: now, progressed: now, since_audio: Duration::ZERO });
    }

    fn finish(&mut self, events: &Receiver<Event>, on_change: &dyn Fn()) {
        let target = self.target.take();
        let Some(taking) = self.taking.take() else {
            self.trigger.done();
            return;
        };
        publish(Snapshot { phase: Phase::Thinking, ..get() }, on_change);
        let (text, recognizer) = taking.dictation.finish();
        self.give_back(recognizer);
        match text {
            Ok(text) if text.trim().is_empty() => {
                publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, on_change)
            }
            Ok(text) => match self.delivery.deliver(&text, target.as_ref()) {
                Delivered::Pasted => self.show(Phase::Pasted, SHOWN, on_change),
                Delivered::Copied => self.show(Phase::Copied, SHOWN, on_change),
                Delivered::Lost => self.show(Phase::Failed, SHOWN_LONGER, on_change),
            },
            Err(err) => self.failed(&err, on_change),
        }
        // A press made while the text was being decoded must not start another dictation.
        while events.try_recv().is_ok() {}
        self.trigger.done();
    }

    fn cancel(&mut self, on_change: &dyn Fn()) {
        self.target = None;
        if let Some(taking) = self.taking.take() {
            let recognizer = taking.dictation.cancel();
            self.give_back(recognizer);
            publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, on_change);
        }
        self.trigger.done();
    }

    fn failed(&mut self, err: &DictationError, on_change: &dyn Fn()) {
        tracing::error!(%err, "dictation failed");
        self.trigger.done();
        self.show(Phase::Failed, SHOWN_LONGER, on_change);
    }

    fn give_back(&mut self, recognizer: Option<Box<dyn Recognizer>>) {
        if let Some((_, engine)) = self.engine.as_mut() {
            engine.give_back(recognizer, Instant::now());
        }
    }

    /// Never called with a recognizer lent out, so replacing the engine drops only an idle one.
    fn engine_for(&mut self, choice: Choice) -> &mut Engine {
        if self.engine.as_ref().is_none_or(|(loaded, _)| *loaded != choice) {
            let wanted = choice.clone();
            let engine = Engine::new(
                move || {
                    let recognizer = WhisperRecognizer::load(
                        &wanted.model,
                        wanted.vad.as_deref(),
                        wanted.device,
                        &wanted.language,
                    )?;
                    Ok(Box::new(recognizer) as Box<dyn Recognizer>)
                },
                Engine::IDLE,
            );
            self.engine = Some((choice, engine));
        }
        &mut self.engine.as_mut().expect("set just above").1
    }

    fn choice(&mut self) -> Option<Choice> {
        let dir = models_dir();
        let (chosen, language, card) = settings::read(|prefs| {
            (
                prefs.text(settings::DICTATION_MODEL, settings::DICTATION_MODEL_DEFAULT),
                prefs.text(settings::DICTATION_LANGUAGE, settings::DICTATION_LANGUAGE_DEFAULT),
                prefs.integer(settings::DICTATION_CARD, settings::DICTATION_CARD_DEFAULT),
            )
        });
        let model = model_in(&dir, &chosen)?;
        let device = match i32::try_from(card) {
            Ok(index) if index >= 0 => Device::Gpu(index),
            _ => *self.main_device.get_or_insert_with(dictation::main_device),
        };
        Some(Choice { model, vad: vad_in(&dir), device, language })
    }
}

fn output_of(target: Option<&WindowRef>) -> String {
    target.map(|target| target.output.clone()).unwrap_or_default()
}

fn models_dir() -> PathBuf {
    directories::ProjectDirs::from("dev", "", "kavverna")
        .map(|dirs| dirs.data_dir().join("models"))
        .unwrap_or_default()
}

/// The model in use, for the self-test.
pub fn model() -> Option<PathBuf> {
    let chosen = settings::text_at(settings::DICTATION_MODEL, settings::DICTATION_MODEL_DEFAULT);
    model_in(&models_dir(), &chosen)
}

/// Only a file name is taken from the setting, so it can never point outside the models.
fn model_in(dir: &Path, chosen: &str) -> Option<PathBuf> {
    let name = Path::new(if chosen.is_empty() { DEFAULT_MODEL } else { chosen }).file_name()?;
    Some(dir.join(name)).filter(|path| path.is_file())
}

fn vad_in(dir: &Path) -> Option<PathBuf> {
    Some(dir.join(VAD_MODEL)).filter(|path| path.is_file())
}

fn vocabulary_in(prefs: &Preferences) -> Vocabulary {
    let words = prefs.texts(settings::DICTATION_WORDS).unwrap_or_default();
    let replacements: Vec<(String, String)> = prefs
        .texts(settings::DICTATION_REPLACEMENTS)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| entry.split_once('\t'))
        .map(|(alias, word)| (alias.to_owned(), word.to_owned()))
        .collect();
    if words.is_empty() && replacements.is_empty() {
        return Vocabulary {
            words: DEFAULT_WORDS.map(str::to_owned).to_vec(),
            replacements: DEFAULT_REPLACEMENTS
                .map(|(alias, word)| (alias.to_owned(), word.to_owned()))
                .to_vec(),
        };
    }
    Vocabulary { words, replacements }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_held_key_starts_and_its_release_finishes() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        assert_eq!(trigger.pressed(start), Action::Start);
        assert_eq!(trigger.released(at(start, 600)), Action::Finish);
    }

    #[test]
    fn a_tap_starts_and_the_next_press_finishes() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        assert_eq!(trigger.pressed(start), Action::Start);
        assert_eq!(trigger.released(at(start, 100)), Action::Nothing);
        assert_eq!(trigger.pressed(at(start, 2000)), Action::Finish);
        assert_eq!(trigger.released(at(start, 2100)), Action::Nothing);
    }

    #[test]
    fn presses_while_finishing_do_nothing() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        trigger.released(at(start, 600));
        assert_eq!(trigger.pressed(at(start, 700)), Action::Nothing);
        assert_eq!(trigger.released(at(start, 1500)), Action::Nothing);
        trigger.done();
        assert_eq!(trigger.pressed(at(start, 1600)), Action::Start);
    }

    #[test]
    fn a_release_without_a_press_does_nothing() {
        let mut trigger = Trigger::default();
        assert_eq!(trigger.released(Instant::now()), Action::Nothing);
        assert_eq!(trigger.pressed(Instant::now()), Action::Start);
    }

    #[test]
    fn a_repeating_held_key_does_not_start_twice() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        assert_eq!(trigger.pressed(at(start, 400)), Action::Nothing);
        assert_eq!(trigger.released(at(start, 800)), Action::Finish);
    }

    #[test]
    fn a_slow_live_pass_alone_is_not_a_stall() {
        assert!(!stalled(Duration::from_millis(100), Duration::from_secs(4)));
    }

    #[test]
    fn audio_that_stopped_arriving_is_a_stall() {
        assert!(stalled(Duration::from_millis(2100), Duration::from_millis(50)));
        assert!(!stalled(Duration::from_secs(2), Duration::from_millis(50)));
    }

    #[test]
    fn progress_gone_for_five_seconds_is_a_stall() {
        assert!(stalled(Duration::ZERO, Duration::from_secs(5)));
    }

    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    #[test]
    fn no_vocabulary_set_gives_the_default_one() {
        let vocabulary = vocabulary_in(&blank());
        assert!(vocabulary.words.contains(&"PipeWire".to_owned()));
        assert_eq!(vocabulary.correct("caverna y pact1"), "Kavverna y pactl");
    }

    #[test]
    fn replacements_are_read_as_alias_tab_word() {
        let mut prefs = blank();
        prefs.set_texts(settings::DICTATION_REPLACEMENTS, &["kuber\tKubernetes".into()]);
        let vocabulary = vocabulary_in(&prefs);
        assert!(vocabulary.words.is_empty());
        assert_eq!(vocabulary.replacements, [("kuber".to_owned(), "Kubernetes".to_owned())]);
    }

    #[test]
    fn the_default_model_is_used_when_none_is_chosen() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(model_in(dir.path(), ""), None);
        std::fs::write(dir.path().join(DEFAULT_MODEL), b"").unwrap();
        assert_eq!(model_in(dir.path(), ""), Some(dir.path().join(DEFAULT_MODEL)));
        assert_eq!(model_in(dir.path(), "ggml-small.bin"), None);
    }

    #[test]
    fn a_chosen_model_stays_inside_the_models() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ggml-small.bin"), b"").unwrap();
        assert_eq!(
            model_in(dir.path(), "../ggml-small.bin"),
            Some(dir.path().join("ggml-small.bin"))
        );
    }
}
