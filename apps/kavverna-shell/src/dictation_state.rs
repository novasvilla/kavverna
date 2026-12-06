use crate::dictation_delivery::{Delivered, Delivery};
use crate::settings;
use crate::tray::{self, Dictating};
use crate::utilities::{self, Part};
use dictation::{
    AdoptError, CATALOGUE, Card, Chime, Config, Device, Dictation, DictationError, DownloadError,
    Engine, MODEL_SOURCE, Microphone, Model, ModelStore, Placer, Progress, Recognizer, VAD,
    VAD_SOURCE, Vocabulary, WhisperRecognizer,
};
use feature_catalog::Feature;
use kde_bridge::windows::WindowRef;
use preferences::Preferences;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
/// A press released sooner than this was a tap, and the dictation runs until the next press.
const TAP: Duration = Duration::from_millis(350);
const NO_AUDIO: Duration = Duration::from_secs(2);
/// A drain error ends the session's progress altogether. A live pass says it is starting and may
/// then hold progress back for as long as the device needs, up to `HUNG_PASS`.
const NO_PROGRESS: Duration = Duration::from_secs(5);
/// Longer than any live pass on the slowest device, so only a hung one.
const HUNG_PASS: Duration = Duration::from_secs(60);
const SLOW_DEVICE: &str = "Slow: graphics card not found";
const SHOWN: Duration = Duration::from_millis(700);
const SHOWN_MUTED: Duration = Duration::from_millis(1500);
const SHOWN_LONGER: Duration = Duration::from_secs(3);
const LIVE_EVERY: Duration = Duration::from_millis(500);
const LIVE_WINDOW: Duration = Duration::from_secs(25);
/// About -45 dBFS, where the pill's meter barely stirs: under it a microphone carries a room,
/// not a voice.
const VOICE_FLOOR: f32 = 0.0056;

const DEFAULT_MODEL: &str = "ggml-large-v3-turbo.bin";
pub const DEFAULT_WORDS: [&str; 8] =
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
    /// The default microphone was muted, so nothing was recorded.
    Muted,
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
    /// Said on the pill until the first words arrive.
    pub notice: String,
    /// Catalogue id, bytes held and bytes expected of the model being downloaded.
    pub download: Option<(String, u64, u64)>,
    /// Why the last download stopped, empty when it finished or was cancelled.
    pub download_failed: String,
    /// Catalogue id, bytes hashed and bytes expected of each model found in another
    /// application's folder and being checked before it is adopted.
    pub found: Vec<(String, u64, u64)>,
}

pub enum Command {
    KeyPressed,
    KeyReleased,
    Cancel,
    /// The pill's check: finish and paste, as a second tap would.
    Finish,
    /// A catalogue id. Only ever sent by the person pressing Download.
    Download(&'static str),
    CancelDownload,
    Delete(&'static str),
    Use(&'static str),
    /// Find the graphics cards, which wakes every driver, so only once settings ask for them.
    Survey,
    /// Adopt the models other Whisper applications already downloaded.
    LookElsewhere,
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
    /// Finished by a click while the key was still held: its repeats and its release belong to
    /// the dictation that just ended.
    Spent,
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
            Held::Down(_) | Held::Finishing | Held::Spent => Action::Nothing,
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
            Held::Spent => {
                self.held = Held::Up;
                Action::Nothing
            }
            Held::Up | Held::Latched | Held::Finishing => Action::Nothing,
        }
    }

    /// A click on the pill or a long silence, ending the dictation as a second tap would.
    pub fn finish_now(&mut self) -> Action {
        match self.held {
            Held::Latched => {
                self.held = Held::Finishing;
                Action::Finish
            }
            Held::Down(_) => {
                self.held = Held::Spent;
                Action::Finish
            }
            Held::Up | Held::Finishing | Held::Spent => Action::Nothing,
        }
    }

    /// Tapped rather than held, so nothing but a tap, a click or silence ends it.
    pub fn hands_free(&self) -> bool {
        self.held == Held::Latched
    }

    /// Cancelled, by a click or a failure. A key still held stays spent until released, or its
    /// repeats would start another dictation straight away.
    pub fn abandon(&mut self) {
        self.held = match self.held {
            Held::Down(_) | Held::Spent => Held::Spent,
            Held::Up | Held::Latched | Held::Finishing => Held::Up,
        };
    }

    /// The dictation is over, whichever way it ended, and the next press starts another.
    pub fn done(&mut self) {
        if self.held != Held::Spent {
            self.held = Held::Up;
        }
    }
}

/// When a dictation last heard someone speak. A gated microphone gives exact zeros between
/// words and an ungated one a noise floor, so the level alone is not enough: words the live
/// pass found count as voice too.
#[derive(Debug)]
pub struct Hush {
    /// Zero never ends a dictation.
    after: Duration,
    voiced: Instant,
    /// The last progress. Quiet is counted up to it and not to the clock: a slow live pass holds
    /// progress back for seconds while the person goes on talking.
    reported: Instant,
    level: f32,
    /// The most words seen so far. A live pass rewords what it already heard, so only more
    /// words than ever before mean somebody said something new.
    words: usize,
}

impl Hush {
    pub fn new(after: Duration, now: Instant) -> Self {
        Self { after, voiced: now, reported: now, level: 0.0, words: 0 }
    }

    pub fn heard(&mut self, level: f32, settled: &str, tentative: &str, now: Instant) {
        // One loud buffer, a knock or a click, should not count as speech on its own.
        self.level = 0.6 * self.level + 0.4 * level;
        let words = settled.split_whitespace().count() + tentative.split_whitespace().count();
        if self.level >= VOICE_FLOOR || words > self.words {
            self.voiced = now;
        }
        self.reported = now;
        self.words = self.words.max(words);
    }

    /// A held key ends on its release, so only a hands-free dictation is ever ended by silence.
    pub fn over(&self, hands_free: bool) -> bool {
        hands_free
            && !self.after.is_zero()
            && self.reported.duration_since(self.voiced) >= self.after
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
    let mut models = Models::default();
    let mut seen: Option<u64> = None;
    let mut wanted = false;

    loop {
        let generation = settings::generation();
        if seen != Some(generation) {
            seen = Some(generation);
            wanted = settings::read(enabled_in) && !utilities::standing_aside();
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
        if on.is_none() && utilities::standing_aside() {
            utilities::report_stopped(Part::Dictation);
        }

        let event = match events.recv_timeout(TICK) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match event {
            Some(Event::Command(Command::Download(id), _)) => models.download(id, &on_change),
            Some(Event::Command(Command::CancelDownload, _)) => models.cancel(),
            Some(Event::Command(Command::Delete(id), _)) => {
                if let Some(path) = models.delete(id, &on_change)
                    && let Some(on) = on.as_mut()
                {
                    on.forget(&path);
                }
            }
            Some(Event::Command(Command::Use(id), _)) => models.choose(id, &on_change),
            Some(Event::Command(Command::Survey, _)) => survey(&on_change),
            Some(Event::Command(Command::LookElsewhere, _)) => models.look_elsewhere(&on_change),
            Some(event @ Event::Command(Command::KeyPressed, _)) => {
                if model().is_none() {
                    models.look_elsewhere(&on_change);
                }
                if let Some(on) = on.as_mut() {
                    on.handle(event, &events, &on_change);
                }
            }
            Some(event) => {
                if let Some(on) = on.as_mut() {
                    on.handle(event, &events, &on_change);
                }
            }
            None => {}
        }
        if let Some(on) = on.as_mut() {
            on.tick(Instant::now(), &events, &on_change);
        }
        models.tick(&on_change);
    }
}

fn survey(on_change: &dyn Fn()) {
    if HARDWARE.get().is_none() {
        surveyed();
        on_change();
    }
}

fn surveyed() -> &'static Hardware {
    HARDWARE.get_or_init(|| Hardware {
        cards: dictation::cards(),
        main_memory: dictation::main_card_memory(),
    })
}

fn catalogued(id: &str) -> Option<&'static Model> {
    CATALOGUE.iter().find(|model| model.id == id)
}

struct Fetch {
    model: &'static Model,
    cancel: Arc<AtomicBool>,
    held: Arc<AtomicU64>,
    /// The model's own result; inside it, why the optional voice detection did not arrive.
    worker: JoinHandle<Result<Option<DownloadError>, DownloadError>>,
}

struct Adoption {
    models: Vec<&'static Model>,
    /// Asked for by Download: shown as a download, and fetched if no copy passes the check.
    asked: Option<&'static Model>,
    found: Arc<Mutex<Vec<(String, u64, u64)>>>,
    /// Each file tried, with how it went.
    worker: JoinHandle<Vec<Adopted>>,
}

type Adopted = (&'static Model, PathBuf, Result<dictation::Placement, AdoptError>);

/// Downloads and adoptions run on a thread of their own, so a key press is never kept waiting
/// behind one; the loop only reads how far it got, once a tick. Only one runs at a time, since
/// both write the model's partial file.
#[derive(Default)]
struct Models {
    fetch: Option<Fetch>,
    shown: Option<(String, u64, u64)>,
    adoption: Option<Adoption>,
    shown_found: Vec<(String, u64, u64)>,
    /// Files that failed their check, never offered again while Kavverna runs.
    rejected: HashSet<PathBuf>,
    /// Files only a copy could place, used only when their model's Download is pressed.
    unshared: HashSet<PathBuf>,
}

impl Models {
    fn download(&mut self, id: &str, on_change: &dyn Fn()) {
        let (Some(model), Some(store)) = (catalogued(id), ModelStore::local()) else {
            return;
        };
        if self.fetch.is_some()
            || self.adoption.is_some()
            || (store.holds(model) && store.holds(&VAD))
        {
            return;
        }
        let was = declined();
        if was.iter().any(|declined| declined == model.id) {
            settings::put_texts(settings::DICTATION_MODELS_DECLINED, &without(was, model.id));
        }
        // A verified copy another app already holds is used instead; the network is the fallback.
        let candidates = asked_for(store.found_elsewhere(&dictation::elsewhere()), model);
        let candidates = offered(candidates, &[], &self.rejected);
        if candidates.is_empty() {
            self.start_download(model, store, on_change);
        } else {
            self.adopt(store, candidates, Placer::COPYING, Some(model), on_change);
        }
    }

    fn start_download(&mut self, model: &'static Model, store: ModelStore, on_change: &dyn Fn()) {
        let cancel = Arc::new(AtomicBool::new(false));
        let held = Arc::new(AtomicU64::new(0));
        let worker = {
            let (cancel, held) = (cancel.clone(), held.clone());
            std::thread::spawn(move || {
                let report = |bytes, _| held.store(bytes, Ordering::Relaxed);
                if !store.holds(model) {
                    dictation::download(&store, model, MODEL_SOURCE, report, &cancel)?;
                }
                // Dictation runs without voice detection, so its failure never costs the model.
                if !store.holds(&VAD) {
                    return Ok(
                        dictation::download(&store, &VAD, VAD_SOURCE, |_, _| {}, &cancel).err()
                    );
                }
                Ok(None)
            })
        };
        tracing::info!(model = model.id, "downloading a speech model");
        self.fetch = Some(Fetch { model, cancel, held, worker });
        self.shown = Some((model.id.to_owned(), 0, model.bytes));
        publish_download(self.shown.clone(), String::new(), on_change);
    }

    fn look_elsewhere(&mut self, on_change: &dyn Fn()) {
        if let Some(store) = ModelStore::local() {
            self.look(store, &dictation::elsewhere(), on_change);
        }
    }

    fn look(&mut self, store: ModelStore, roots: &[PathBuf], on_change: &dyn Fn()) {
        if self.fetch.is_some() || self.adoption.is_some() {
            return;
        }
        let candidates = offered(store.found_elsewhere(roots), &declined(), &self.rejected);
        let candidates: Vec<_> =
            candidates.into_iter().filter(|(_, path)| !self.unshared.contains(path)).collect();
        if !candidates.is_empty() {
            self.adopt(store, candidates, Placer::SHARED, None, on_change);
        }
    }

    fn adopt(
        &mut self,
        store: ModelStore,
        candidates: Vec<(&'static Model, PathBuf)>,
        placer: Placer,
        asked: Option<&'static Model>,
        on_change: &dyn Fn(),
    ) {
        let mut models: Vec<&'static Model> = Vec::new();
        for (model, _) in &candidates {
            if !models.contains(model) {
                models.push(model);
            }
        }
        let found = Arc::new(Mutex::new(
            models.iter().map(|model| (model.id.to_owned(), 0, model.bytes)).collect(),
        ));
        let worker = {
            let found = found.clone();
            std::thread::Builder::new()
                .name("kavverna-models".to_owned())
                .spawn(move || adopt_found(&store, candidates, placer, &found))
        };
        let Ok(worker) = worker else {
            return;
        };
        self.adoption = Some(Adoption { models, asked, found, worker });
        self.tick_adoption(on_change);
    }

    fn cancel(&self) {
        if let Some(fetch) = &self.fetch {
            fetch.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Returns the deleted file, so a recognizer loaded from it can be let go.
    fn delete(&self, id: &str, on_change: &dyn Fn()) -> Option<PathBuf> {
        let (model, store) = (catalogued(id)?, ModelStore::local()?);
        // The download or adoption thread is still writing this model's partial file.
        if self.fetch.as_ref().is_some_and(|fetch| fetch.model.id == model.id)
            || self.adoption.as_ref().is_some_and(|adoption| adoption.models.contains(&model))
        {
            return None;
        }
        let path = store.path(model);
        let in_use = self::model().as_deref() == Some(path.as_path());
        if let Err(err) = store.delete(model) {
            tracing::error!(%err, model = model.id, "could not delete a speech model");
            return None;
        }
        if in_use {
            settings::put_text(settings::DICTATION_MODEL, "");
        }
        settings::put_texts(settings::DICTATION_MODELS_DECLINED, &with(declined(), model.id));
        tracing::info!(model = model.id, "deleted a speech model");
        on_change();
        Some(path)
    }

    fn choose(&self, id: &str, on_change: &dyn Fn()) {
        let (Some(model), Some(store)) = (catalogued(id), ModelStore::local()) else {
            return;
        };
        if store.holds(model) {
            settings::put_text(settings::DICTATION_MODEL, model.file);
            on_change();
        }
    }

    fn tick(&mut self, on_change: &dyn Fn()) {
        self.tick_adoption(on_change);
        self.tick_fetch(on_change);
    }

    fn tick_adoption(&mut self, on_change: &dyn Fn()) {
        let Some(adoption) = &self.adoption else {
            return;
        };
        if !adoption.worker.is_finished() {
            let now = lock_found(&adoption.found).clone();
            if let Some(asked) = adoption.asked {
                let shown = now.into_iter().find(|entry| entry.0 == asked.id);
                if shown.is_some() && shown != self.shown {
                    self.shown = shown;
                    publish_download(self.shown.clone(), String::new(), on_change);
                }
            } else if now != self.shown_found {
                self.shown_found = now;
                publish_found(self.shown_found.clone(), on_change);
            }
            return;
        }
        let adoption = self.adoption.take().expect("checked just above");
        self.shown_found.clear();
        let mut adopted = Vec::new();
        for (model, path, result) in adoption.worker.join().unwrap_or_default() {
            match result {
                Ok(placement) => {
                    tracing::info!(model = model.id, from = %path.display(), ?placement,
                        "adopted a speech model found on disk");
                    adopted.push(model);
                }
                Err(AdoptError::WouldCopy) => {
                    tracing::debug!(model = model.id, from = %path.display(),
                        "a model found on disk is on another filesystem; left for Download");
                    self.unshared.insert(path);
                }
                Err(err) => {
                    tracing::debug!(%err, model = model.id, from = %path.display(),
                        "a model found on disk was not adopted");
                    self.rejected.insert(path);
                }
            }
        }
        if model().is_none()
            && let Some(first) = first_choice(&adopted, recommended())
        {
            settings::put_text(settings::DICTATION_MODEL, first.file);
        }
        publish_found(Vec::new(), on_change);
        if let Some(asked) = adoption.asked {
            self.shown = None;
            publish_download(None, String::new(), on_change);
            if let Some(store) = ModelStore::local()
                && !(store.holds(asked) && store.holds(&VAD))
            {
                self.start_download(asked, store, on_change);
            }
        }
    }

    fn tick_fetch(&mut self, on_change: &dyn Fn()) {
        let Some(fetch) = &self.fetch else {
            return;
        };
        if !fetch.worker.is_finished() {
            let now = Some((
                fetch.model.id.to_owned(),
                fetch.held.load(Ordering::Relaxed),
                fetch.model.bytes,
            ));
            if now != self.shown {
                self.shown = now;
                publish_download(self.shown.clone(), String::new(), on_change);
            }
            return;
        }
        let fetch = self.fetch.take().expect("checked just above");
        self.shown = None;
        let failed = match fetch.worker.join() {
            Ok(Ok(vad)) => {
                tracing::info!(model = fetch.model.id, "speech model downloaded");
                // Otherwise the first model downloaded would sit unused until Use was pressed.
                if model().is_none() {
                    settings::put_text(settings::DICTATION_MODEL, fetch.model.file);
                }
                match vad {
                    None | Some(DownloadError::Cancelled) => String::new(),
                    Some(err) => {
                        tracing::warn!(%err, "voice detection download failed");
                        format!("Voice detection: {err}")
                    }
                }
            }
            Ok(Err(DownloadError::Cancelled)) => String::new(),
            Ok(Err(err)) => {
                tracing::error!(%err, model = fetch.model.id, "speech model download failed");
                capitalised(&err.to_string())
            }
            Err(_) => "The download stopped unexpectedly".to_owned(),
        };
        publish_download(None, failed, on_change);
    }
}

fn declined() -> Vec<String> {
    settings::texts_at(settings::DICTATION_MODELS_DECLINED).unwrap_or_default()
}

fn with(mut ids: Vec<String>, id: &str) -> Vec<String> {
    if !ids.iter().any(|held| held == id) {
        ids.push(id.to_owned());
    }
    ids
}

fn without(mut ids: Vec<String>, id: &str) -> Vec<String> {
    ids.retain(|held| held != id);
    ids
}

fn offered(
    found: Vec<(&'static Model, PathBuf)>,
    declined: &[String],
    rejected: &HashSet<PathBuf>,
) -> Vec<(&'static Model, PathBuf)> {
    found
        .into_iter()
        .filter(|(model, path)| {
            !rejected.contains(path) && !declined.iter().any(|id| id == model.id)
        })
        .collect()
}

/// The files Download may use for `model`: its own, and voice detection's, which it fetches too.
fn asked_for(
    found: Vec<(&'static Model, PathBuf)>,
    model: &'static Model,
) -> Vec<(&'static Model, PathBuf)> {
    found.into_iter().filter(|(found, _)| found.id == model.id || found.id == VAD.id).collect()
}

/// Each model is placed from the first of its files that passes the check; the others are
/// left untried.
fn adopt_found(
    store: &ModelStore,
    candidates: Vec<(&'static Model, PathBuf)>,
    placer: Placer,
    found: &Mutex<Vec<(String, u64, u64)>>,
) -> Vec<Adopted> {
    let never = AtomicBool::new(false);
    let mut tried = Vec::new();
    for (at, (model, path)) in candidates.iter().enumerate() {
        if store.holds(model) {
            continue;
        }
        let report = |hashed, total| {
            if let Some(entry) = lock_found(found).iter_mut().find(|entry| entry.0 == model.id) {
                *entry = (model.id.to_owned(), hashed, total);
            }
        };
        let result = store.adopt(model, path, placer, report, &never);
        let another = candidates[at + 1..].iter().any(|(later, _)| later.id == model.id);
        if result.is_ok() || !another {
            lock_found(found).retain(|entry| entry.0 != model.id);
        }
        tried.push((*model, path.clone(), result));
    }
    tried
}

/// The recommended model when it was among those adopted, otherwise the first of them.
fn first_choice(adopted: &[&'static Model], recommended: Option<&str>) -> Option<&'static Model> {
    let speech: Vec<&'static Model> =
        adopted.iter().copied().filter(|model| model.id != VAD.id).collect();
    speech
        .iter()
        .copied()
        .find(|model| Some(model.id) == recommended)
        .or_else(|| speech.first().copied())
}

fn lock_found(found: &Mutex<Vec<(String, u64, u64)>>) -> MutexGuard<'_, Vec<(String, u64, u64)>> {
    found.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The dictation's own snapshots are built from scratch, so the download they know nothing
/// about is carried over rather than wiped.
fn publish(mut snapshot: Snapshot, on_change: &dyn Fn()) {
    let phase = snapshot.phase;
    let was = {
        let mut held = lock();
        let was = held.as_ref().map(|old| old.phase);
        if let Some(old) = held.take() {
            snapshot.download = old.download;
            snapshot.download_failed = old.download_failed;
            snapshot.found = old.found;
        }
        *held = Some(snapshot);
        was
    };
    if was != Some(phase) {
        tray::follow_dictation(match phase {
            Phase::Loading | Phase::Listening => Dictating::Listening,
            Phase::Thinking => Dictating::Thinking,
            _ => Dictating::No,
        });
    }
    on_change();
}

fn publish_download(download: Option<(String, u64, u64)>, failed: String, on_change: &dyn Fn()) {
    {
        let mut held = lock();
        let snapshot = held.get_or_insert_with(Snapshot::default);
        snapshot.download = download;
        snapshot.download_failed = failed;
    }
    on_change();
}

fn recommended() -> Option<&'static str> {
    let hardware = hardware()?;
    let language =
        settings::text_at(settings::DICTATION_LANGUAGE, settings::DICTATION_LANGUAGE_DEFAULT);
    Some(dictation::recommend(hardware.main_memory, hardware.main_memory.is_some(), &language).id)
}

fn publish_found(found: Vec<(String, u64, u64)>, on_change: &dyn Fn()) {
    lock().get_or_insert_with(Snapshot::default).found = found;
    on_change();
}

/// The graphics cards and the main one's memory, found once.
pub struct Hardware {
    pub cards: Vec<Card>,
    pub main_memory: Option<u64>,
}

impl Hardware {
    pub fn card_missing(&self) -> bool {
        dictation::no_discrete_card(&self.cards)
    }
}

static HARDWARE: OnceLock<Hardware> = OnceLock::new();

pub fn hardware() -> Option<&'static Hardware> {
    HARDWARE.get()
}

fn enabled_in(prefs: &Preferences) -> bool {
    settings::switched_on_in(prefs, Feature::Dictation)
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
    decoding: bool,
    hush: Hush,
}

fn stalled(since_audio: Duration, since_progress: Duration, decoding: bool) -> bool {
    since_audio > NO_AUDIO || since_progress >= if decoding { HUNG_PASS } else { NO_PROGRESS }
}

struct On {
    events: Sender<Event>,
    trigger: Trigger,
    taking: Option<Taking>,
    engine: Option<(Choice, Engine)>,
    delivery: Delivery,
    /// The screen of the window that had focus when the dictation started, where the pill shows.
    output: String,
    notice: &'static str,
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
            output: String::new(),
            notice: "",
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
                taking.decoding = progress.decoding;
                taking.hush.heard(progress.level, &progress.settled, &progress.tentative, now);
                tracing::debug!(
                    settled = progress.settled.chars().count(),
                    tentative = progress.tentative.chars().count(),
                    level = progress.level,
                    silent = progress.silent,
                    "dictation heard"
                );
                publish(
                    Snapshot {
                        phase: Phase::Listening,
                        settled: progress.settled,
                        tentative: progress.tentative,
                        level: progress.level,
                        silent: progress.silent,
                        elapsed: now.duration_since(taking.started),
                        output: self.output.clone(),
                        notice: self.notice.to_owned(),
                        ..Snapshot::default()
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
            Event::Command(Command::Cancel, _) => self.cancel(Phase::Idle, events, on_change),
            Event::Command(Command::Finish, _) => {
                if self.taking.is_some() && self.trigger.finish_now() == Action::Finish {
                    self.finish(events, on_change);
                }
            }
            Event::Command(_, _) => {}
        }
    }

    /// A deleted model's recognizer is let go now rather than when it next sits idle.
    fn forget(&mut self, model: &Path) {
        if self.taking.is_none()
            && self.engine.as_ref().is_some_and(|(choice, _)| choice.model == model)
        {
            self.engine = None;
        }
    }

    fn tick(&mut self, now: Instant, events: &Receiver<Event>, on_change: &dyn Fn()) {
        if self.taking.as_ref().is_some_and(|taking| taking.hush.over(self.trigger.hands_free()))
            && self.trigger.finish_now() == Action::Finish
        {
            tracing::info!("dictation finished after a silence");
            self.finish(events, on_change);
        }
        if self.taking.as_ref().is_some_and(|taking| {
            stalled(taking.since_audio, now.duration_since(taking.progressed), taking.decoding)
        }) {
            tracing::error!("the dictation stopped hearing the microphone");
            self.cancel(Phase::Failed, events, on_change);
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
            crate::dictation_view::want_model();
            return;
        };
        // A muted source still delivers silence, which transcribes to nothing and says nothing.
        if crate::mixer_state::default_input_muted() {
            self.trigger.done();
            self.shown_until = Some(Instant::now() + SHOWN_MUTED);
            // A held key repeats, and each repeat lands here again.
            if get().phase == Phase::Muted {
                return;
            }
            tracing::warn!("the default microphone is muted, dictation not started");
            let output = output_of(self.delivery.active_window().as_ref());
            publish(Snapshot { phase: Phase::Muted, output, ..Snapshot::default() }, on_change);
            return;
        }
        tracing::info!("dictation started");
        let microphone = match Microphone::open(None) {
            Ok(microphone) => microphone,
            Err(err) => return self.failed(&err, on_change),
        };
        // After the microphone, never before, so it cannot hold the first words back. The click
        // stays in the recording; voice detection drops it from a take with no speech.
        if sounds() {
            Chime::Ready.play();
        }
        // Known before the pill shows: it picks its screen once, as it appears.
        self.output = output_of(self.delivery.active_window().as_ref());
        self.notice = if surveyed().card_missing() {
            tracing::warn!("no discrete graphics card visible, speech recognition will be slow");
            SLOW_DEVICE
        } else {
            ""
        };
        let starting = Snapshot {
            output: self.output.clone(),
            notice: self.notice.to_owned(),
            ..Snapshot::default()
        };
        publish(Snapshot { phase: Phase::Loading, ..starting.clone() }, on_change);
        publish(Snapshot { phase: Phase::Listening, ..starting }, on_change);
        let language = choice.language.clone();
        let engine = self.engine_for(choice);
        let recognizer = match engine.take() {
            Ok(recognizer) => recognizer,
            Err(err) => return self.failed(&err, on_change),
        };
        let pace = engine.pace();
        // Without the discrete card a live pass takes seconds, and one in flight at release
        // doubles the wait for the text.
        if surveyed().card_missing() {
            pace.set_slow();
        }
        let config = Config {
            language,
            vocabulary: settings::read(vocabulary_in),
            live_every: LIVE_EVERY,
            live_window: LIVE_WINDOW,
            pace,
        };
        let events = self.events.clone();
        let dictation = Dictation::start(config, Box::new(microphone), recognizer, move |p| {
            let _ = events.send(Event::Progress(p));
        });
        let now = Instant::now();
        let silence =
            settings::integer_at(settings::DICTATION_SILENCE, settings::DICTATION_SILENCE_DEFAULT);
        let hush = Hush::new(Duration::from_secs(u64::try_from(silence).unwrap_or(0)), now);
        self.taking = Some(Taking {
            dictation,
            started: now,
            progressed: now,
            since_audio: Duration::ZERO,
            decoding: false,
            hush,
        });
    }

    fn finish(&mut self, events: &Receiver<Event>, on_change: &dyn Fn()) {
        let Some(taking) = self.taking.take() else {
            self.trigger.done();
            return;
        };
        let taking_seconds = taking.started.elapsed().as_secs_f32();
        publish(Snapshot { phase: Phase::Thinking, ..get() }, on_change);
        let (text, recognizer) = taking.dictation.finish_after(|| {
            if sounds() {
                Chime::Done.play();
            }
        });
        self.give_back(recognizer);
        match &text {
            Ok(text) => tracing::info!(
                chars = text.chars().count(),
                seconds = taking_seconds,
                "dictation transcribed"
            ),
            Err(err) => tracing::warn!(%err, "dictation ended without text"),
        }
        match text {
            Ok(text) if text.trim().is_empty() => {
                publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, on_change)
            }
            Ok(text) => match {
                let delivered = self.delivery.deliver(&text);
                tracing::info!(?delivered, "dictation delivered");
                delivered
            } {
                Delivered::Pasted => self.show(Phase::Pasted, SHOWN, on_change),
                Delivered::Copied => self.show(Phase::Copied, SHOWN, on_change),
                Delivered::Lost => self.show(Phase::Failed, SHOWN_LONGER, on_change),
            },
            Err(err) => self.failed(&err, on_change),
        }
        drop_keys(events, &self.events);
        self.trigger.done();
    }

    /// `phase` is what the pill shows from now on, so a stall goes straight to Failed rather
    /// than leaving and coming back.
    fn cancel(&mut self, phase: Phase, events: &Receiver<Event>, on_change: &dyn Fn()) {
        if let Some(taking) = self.taking.take() {
            // The join waits out a live pass, seconds on a slow device; the pill goes at once.
            publish(Snapshot { phase, ..Snapshot::default() }, on_change);
            let recognizer = taking.dictation.cancel();
            self.give_back(recognizer);
            // A press made during the join would start a take with no pill having asked for it.
            drop_keys(events, &self.events);
        }
        self.trigger.abandon();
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
        let device = saved_card(card, &surveyed().cards)
            .unwrap_or_else(|| *self.main_device.get_or_insert_with(dictation::main_device));
        Some(Choice { model, vad: vad_in(&dir), device, language })
    }
}

fn sounds() -> bool {
    settings::bool_at(settings::DICTATION_SOUNDS, settings::DICTATION_SOUNDS_DEFAULT)
}

/// A card that has vanished, as one hidden by a driver mismatch does, falls back to the
/// automatic pick rather than to whatever whisper.cpp makes of an index it does not have.
fn saved_card(card: i64, cards: &[Card]) -> Option<Device> {
    let index = i32::try_from(card).ok().filter(|index| *index >= 0)?;
    cards.iter().any(|known| known.index == index).then_some(Device::Gpu(index))
}

/// A press made while the text was being decoded must not start another dictation, but a
/// settings command sent meanwhile still has to arrive, and so does a release: it is what frees
/// a key still held when a click finished its dictation.
fn drop_keys(events: &Receiver<Event>, again: &Sender<Event>) {
    let kept: Vec<Event> = events
        .try_iter()
        .filter(|event| {
            !matches!(
                event,
                Event::Progress(_)
                    | Event::Command(Command::KeyPressed | Command::Cancel | Command::Finish, _)
            )
        })
        .collect();
    for event in kept {
        let _ = again.send(event);
    }
}

fn output_of(target: Option<&WindowRef>) -> String {
    target.map(|target| target.output.clone()).unwrap_or_default()
}

fn models_dir() -> PathBuf {
    ModelStore::local().map(|store| store.root().to_owned()).unwrap_or_default()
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
    Some(dir.join(VAD.file)).filter(|path| path.is_file())
}

/// Each list falls back to its default only while it was never set, so editing the words in
/// settings keeps the replacements nobody has a control for yet.
fn vocabulary_in(prefs: &Preferences) -> Vocabulary {
    let words = words_in(prefs);
    let replacements = match prefs.texts(settings::DICTATION_REPLACEMENTS) {
        Some(entries) => entries
            .iter()
            .filter_map(|entry| entry.split_once('\t'))
            .map(|(alias, word)| (alias.to_owned(), word.to_owned()))
            .collect(),
        None => {
            DEFAULT_REPLACEMENTS.map(|(alias, word)| (alias.to_owned(), word.to_owned())).to_vec()
        }
    };
    Vocabulary { words, replacements }
}

pub fn words_in(prefs: &Preferences) -> Vec<String> {
    prefs
        .texts(settings::DICTATION_WORDS)
        .unwrap_or_else(|| DEFAULT_WORDS.map(str::to_owned).to_vec())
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
        assert!(!stalled(Duration::from_millis(100), Duration::from_secs(4), false));
    }

    #[test]
    fn audio_that_stopped_arriving_is_a_stall() {
        assert!(stalled(Duration::from_millis(2100), Duration::from_millis(50), false));
        assert!(!stalled(Duration::from_secs(2), Duration::from_millis(50), false));
    }

    #[test]
    fn progress_gone_for_five_seconds_is_a_stall() {
        assert!(stalled(Duration::ZERO, Duration::from_secs(5), false));
    }

    #[test]
    fn a_saved_card_that_has_vanished_reads_as_automatic() {
        let integrated = Card { index: 0, description: String::new(), integrated: true, memory: 0 };
        assert_eq!(saved_card(0, std::slice::from_ref(&integrated)), Some(Device::Gpu(0)));
        assert_eq!(saved_card(1, std::slice::from_ref(&integrated)), None);
        assert_eq!(saved_card(-1, std::slice::from_ref(&integrated)), None);
    }

    #[test]
    fn a_live_pass_longer_than_no_progress_is_not_a_stall() {
        assert!(!stalled(Duration::from_millis(50), NO_PROGRESS * 3, true));
        assert!(stalled(NO_AUDIO * 2, NO_PROGRESS * 3, true));
    }

    #[test]
    fn a_live_pass_that_never_ends_is_a_stall() {
        assert!(stalled(Duration::from_millis(50), HUNG_PASS, true));
    }

    struct Quiet;

    impl dictation::AudioSource for Quiet {
        fn drain(&mut self, _: &mut Vec<f32>) -> Result<(), DictationError> {
            Ok(())
        }

        fn level(&self) -> f32 {
            0.0
        }
    }

    struct Unheard;

    impl Recognizer for Unheard {
        fn transcribe(
            &mut self,
            _: &[f32],
            _: &str,
        ) -> Result<Vec<dictation::Segment>, DictationError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn keys_pressed_while_cancel_joins_do_not_start_a_late_take() {
        let (events_out, events) = channel();
        let mut on = On::new(events_out.clone());
        let config = Config {
            language: "es".into(),
            vocabulary: Default::default(),
            live_every: Duration::from_secs(3600),
            live_window: LIVE_WINDOW,
            pace: Default::default(),
        };
        let dictation = Dictation::start(config, Box::new(Quiet), Box::new(Unheard), |_| {});
        let now = Instant::now();
        on.taking = Some(Taking {
            dictation,
            started: now,
            progressed: now,
            since_audio: Duration::ZERO,
            decoding: false,
            hush: Hush::new(Duration::ZERO, now),
        });
        for command in [Command::KeyPressed, Command::KeyReleased] {
            events_out.send(Event::Command(command, now)).unwrap();
        }
        on.cancel(Phase::Idle, &events, &|| {});
        let left: Vec<Event> = events.try_iter().collect();
        assert_eq!(left.len(), 1);
        assert!(matches!(left[0], Event::Command(Command::KeyReleased, _)));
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
        assert!(vocabulary.words.contains(&"PipeWire".to_owned()));
        assert_eq!(vocabulary.replacements, [("kuber".to_owned(), "Kubernetes".to_owned())]);
    }

    #[test]
    fn setting_the_words_keeps_the_default_replacements() {
        let mut prefs = blank();
        prefs.set_texts(settings::DICTATION_WORDS, &["Kubernetes".into()]);
        let vocabulary = vocabulary_in(&prefs);
        assert_eq!(vocabulary.words, ["Kubernetes"]);
        assert_eq!(vocabulary.correct("caverna"), "Kavverna");
    }

    #[test]
    fn words_cleared_on_purpose_stay_cleared() {
        let mut prefs = blank();
        prefs.set_texts(settings::DICTATION_WORDS, &[]);
        assert!(vocabulary_in(&prefs).words.is_empty());
    }

    #[test]
    fn a_dictation_snapshot_keeps_the_download_and_the_check_going_on() {
        publish_download(Some(("small".to_owned(), 5, 10)), String::new(), &|| {});
        publish_found(vec![("base".to_owned(), 3, 9)], &|| {});
        publish(Snapshot { phase: Phase::Idle, ..Snapshot::default() }, &|| {});
        assert_eq!(get().phase, Phase::Idle);
        assert_eq!(get().download, Some(("small".to_owned(), 5, 10)));
        assert_eq!(get().found, [("base".to_owned(), 3, 9)]);
    }

    fn model_of(body: &[u8]) -> &'static Model {
        use sha2::Digest;
        let sha256: String =
            sha2::Sha256::digest(body).iter().map(|byte| format!("{byte:02x}")).collect();
        Box::leak(Box::new(Model {
            id: "fake",
            file: "ggml-fake.bin",
            bytes: body.len() as u64,
            sha256: Box::leak(sha256.into_boxed_str()),
            multilingual: true,
        }))
    }

    #[test]
    fn a_model_is_adopted_from_the_first_copy_that_passes_its_check() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let mut other = body.clone();
        other[0] ^= 0xff;
        let dir = tempfile::tempdir().unwrap();
        let (bad, good, spare) =
            (dir.path().join("a.bin"), dir.path().join("b.bin"), dir.path().join("c.bin"));
        std::fs::write(&bad, &other).unwrap();
        std::fs::write(&good, &body).unwrap();
        std::fs::write(&spare, &body).unwrap();
        let store = ModelStore::at(dir.path().join("models"));
        let found = Mutex::new(vec![(model.id.to_owned(), 0, model.bytes)]);

        let tried = adopt_found(
            &store,
            vec![(model, bad.clone()), (model, good.clone()), (model, spare)],
            Placer::SHARED,
            &found,
        );

        assert_eq!(tried.len(), 2);
        assert!(matches!(tried[0], (_, ref path, Err(AdoptError::Checksum)) if *path == bad));
        assert!(matches!(tried[1], (_, ref path, Ok(_)) if *path == good));
        assert!(store.holds(model));
        assert_eq!(std::fs::read(&bad).unwrap(), other);
        assert!(lock_found(&found).is_empty());
    }

    /// Another filesystem, where neither a clone nor a hard link can share the blocks.
    const ON_ANOTHER_DISK: Placer = Placer { share: |_, _| None, copy: false };

    #[test]
    fn a_scan_adopts_nothing_that_only_a_copy_could_place() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("elsewhere.bin");
        std::fs::write(&source, &body).unwrap();
        let store = ModelStore::at(dir.path().join("models"));
        let found = Mutex::new(vec![(model.id.to_owned(), 0, model.bytes)]);

        let tried = adopt_found(&store, vec![(model, source)], ON_ANOTHER_DISK, &found);

        assert!(matches!(tried[0], (_, _, Err(AdoptError::WouldCopy))));
        assert!(!store.holds(model));
        assert!(lock_found(&found).is_empty());
    }

    #[test]
    fn download_copies_a_verified_model_from_disk_instead_of_the_network() {
        let body = vec![7; 4096];
        let model = model_of(&body);
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("elsewhere.bin");
        std::fs::write(&source, &body).unwrap();
        let store = ModelStore::at(dir.path().join("models"));
        let found = Mutex::new(vec![(model.id.to_owned(), 0, model.bytes)]);
        let asked = Placer { copy: true, ..ON_ANOTHER_DISK };

        let tried = adopt_found(&store, vec![(model, source.clone())], asked, &found);

        assert!(matches!(tried[0], (_, _, Ok(dictation::Placement::Copy))));
        assert_eq!(std::fs::read(store.path(model)).unwrap(), body);
        assert_eq!(std::fs::read(&source).unwrap(), body);
    }

    #[test]
    fn download_looks_only_at_its_model_and_voice_detection() {
        let (small, base) = (catalogued("small").unwrap(), catalogued("base").unwrap());
        let found = vec![
            (base, PathBuf::from("/a/ggml-base.bin")),
            (small, PathBuf::from("/a/ggml-small.bin")),
            (&VAD, PathBuf::from("/a/vad.bin")),
        ];
        let kept: Vec<&str> = asked_for(found, small).iter().map(|(model, _)| model.id).collect();
        assert_eq!(kept, ["small", "vad"]);
    }

    #[test]
    fn a_deleted_model_is_not_adopted_again_until_downloaded() {
        let home = tempfile::tempdir().unwrap();
        let store = ModelStore::at(home.path().join(".local/share/kavverna/models"));
        let small = catalogued("small").unwrap();
        let handy = home.path().join(".local/share/com.pais.handy/models/ggml-small.bin");
        std::fs::create_dir_all(handy.parent().unwrap()).unwrap();
        std::fs::File::create(&handy).unwrap().set_len(small.bytes).unwrap();
        let roots = dictation::elsewhere_in(home.path());
        let scan =
            |declined: &[String]| offered(store.found_elsewhere(&roots), declined, &HashSet::new());

        let deleted = with(Vec::new(), "small");
        assert!(scan(&deleted).is_empty());

        let downloaded = without(deleted, "small");
        assert_eq!(scan(&downloaded), [(small, handy)]);
    }

    #[test]
    fn the_recommended_model_is_chosen_first_among_those_adopted() {
        let (small, turbo) = (catalogued("small").unwrap(), catalogued("turbo").unwrap());
        assert_eq!(first_choice(&[&VAD, small, turbo], Some("turbo")), Some(turbo));
        assert_eq!(first_choice(&[&VAD, small, turbo], None), Some(small));
        assert_eq!(first_choice(&[&VAD], Some("turbo")), None);
    }

    #[test]
    fn a_settings_command_sent_while_decoding_survives_the_drain() {
        let (events_out, events) = channel();
        for command in
            [Command::KeyPressed, Command::Use("small"), Command::Finish, Command::KeyReleased]
        {
            events_out.send(Event::Command(command, Instant::now())).unwrap();
        }
        drop_keys(&events, &events_out);
        let left: Vec<Event> = events.try_iter().collect();
        assert_eq!(left.len(), 2);
        assert!(matches!(left[0], Event::Command(Command::Use("small"), _)));
        assert!(matches!(left[1], Event::Command(Command::KeyReleased, _)));
    }

    #[test]
    fn a_click_finishes_a_tapped_dictation_like_a_second_tap() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        trigger.released(at(start, 100));
        assert_eq!(trigger.finish_now(), Action::Finish);
        assert_eq!(trigger.finish_now(), Action::Nothing);
        trigger.done();
        assert_eq!(trigger.pressed(at(start, 3000)), Action::Start);
    }

    #[test]
    fn a_click_during_a_hold_leaves_the_held_key_spent_until_released() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        assert_eq!(trigger.finish_now(), Action::Finish);
        trigger.done();
        assert_eq!(trigger.pressed(at(start, 900)), Action::Nothing);
        assert_eq!(trigger.released(at(start, 1200)), Action::Nothing);
        assert_eq!(trigger.pressed(at(start, 2000)), Action::Start);
    }

    #[test]
    fn a_cancel_during_a_hold_ignores_the_repeats_that_follow() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        trigger.abandon();
        assert_eq!(trigger.pressed(at(start, 900)), Action::Nothing);
        trigger.released(at(start, 1200));
        assert_eq!(trigger.pressed(at(start, 2000)), Action::Start);
    }

    #[test]
    fn a_cancelled_tap_lets_the_next_press_start() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        trigger.released(at(start, 100));
        trigger.abandon();
        assert_eq!(trigger.pressed(at(start, 2000)), Action::Start);
    }

    #[test]
    fn a_click_with_nothing_running_does_nothing() {
        assert_eq!(Trigger::default().finish_now(), Action::Nothing);
    }

    #[test]
    fn only_a_tapped_dictation_is_hands_free() {
        let (mut trigger, start) = (Trigger::default(), Instant::now());
        trigger.pressed(start);
        assert!(!trigger.hands_free());
        trigger.released(at(start, 100));
        assert!(trigger.hands_free());
    }

    const FIVE: Duration = Duration::from_secs(5);

    /// Feeds one progress every 100 ms from `from` through `through`, all alike.
    fn feed(hush: &mut Hush, start: Instant, from: u64, through: u64, level: f32, words: &str) {
        for step in (from..=through).step_by(100) {
            hush.heard(level, words, "", at(start, step));
        }
    }

    #[test]
    fn exact_zeros_from_a_gated_microphone_end_a_hands_free_dictation() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        feed(&mut hush, start, 0, 900, 0.05, "");
        // The smoothed level takes a few buffers to fall under the floor once speech stops.
        feed(&mut hush, start, 1000, 6200, 0.0, "");
        assert!(!hush.over(true));
        hush.heard(0.0, "", "", at(start, 6300));
        assert!(hush.over(true));
    }

    #[test]
    fn a_noise_floor_below_the_threshold_is_silence() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        feed(&mut hush, start, 0, 4900, 0.003, "");
        assert!(!hush.over(true));
        hush.heard(0.003, "", "", at(start, 5000));
        assert!(hush.over(true));
    }

    #[test]
    fn a_voice_above_the_floor_keeps_it_going() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        feed(&mut hush, start, 0, 8000, 0.02, "");
        assert!(!hush.over(true));
    }

    #[test]
    fn new_words_at_a_low_level_count_as_voice() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        hush.heard(0.001, "uno", "", at(start, 2000));
        hush.heard(0.001, "uno", "dos", at(start, 4000));
        hush.heard(0.001, "uno dos", "tres", at(start, 6000));
        hush.heard(0.001, "uno dos", "tres", at(start, 10_900));
        assert!(!hush.over(true));
        hush.heard(0.001, "uno dos", "tres", at(start, 11_000));
        assert!(hush.over(true));
    }

    #[test]
    fn a_slow_live_pass_is_not_silence() {
        let start = Instant::now();
        let mut hush = Hush::new(Duration::from_secs(3), start);
        hush.heard(0.02, "uno", "", at(start, 1000));
        // No progress at all while a pass runs for four seconds.
        assert!(!hush.over(true));
        hush.heard(0.02, "uno dos tres", "", at(start, 5000));
        assert!(!hush.over(true));
    }

    #[test]
    fn words_reworded_on_silence_are_not_voice() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        hush.heard(0.0, "", "hola que tal", at(start, 500));
        hush.heard(0.0, "", "hola, qué tal", at(start, 2000));
        hush.heard(0.0, "hola", "qué", at(start, 4000));
        hush.heard(0.0, "hola", "qué tal", at(start, 5500));
        assert!(hush.over(true));
    }

    #[test]
    fn a_held_key_is_never_ended_by_silence() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        feed(&mut hush, start, 0, 20_000, 0.0, "");
        assert!(!hush.over(false));
    }

    #[test]
    fn silence_set_to_off_never_ends_it() {
        let start = Instant::now();
        let mut hush = Hush::new(Duration::ZERO, start);
        feed(&mut hush, start, 0, 20_000, 0.0, "");
        assert!(!hush.over(true));
    }

    #[test]
    fn a_single_knock_is_not_voice() {
        let start = Instant::now();
        let mut hush = Hush::new(FIVE, start);
        hush.heard(0.0, "", "", at(start, 1000));
        hush.heard(0.01, "", "", at(start, 1100));
        feed(&mut hush, start, 1200, 5000, 0.0, "");
        assert!(hush.over(true));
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
