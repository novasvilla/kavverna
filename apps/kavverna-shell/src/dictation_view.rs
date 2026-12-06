use crate::dictation_state::{self, Command, Hardware, Phase, Snapshot};
use crate::settings;
use cxx_qt::Threading;
use cxx_qt_lib::QString;
use dictation::{CATALOGUE, Card, ModelStore};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!(<QtGui/QWindow>);
        type QWindow;
    }

    #[namespace = "kavverna"]
    unsafe extern "C++" {
        include!("kavverna-shell/src/input_region.h");
        #[cxx_name = "takeClicksWithin"]
        unsafe fn take_clicks_within(window: *mut QWindow, x: i32, y: i32, width: i32, height: i32);
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(i32, phase)]
        #[qproperty(QString, settled)]
        #[qproperty(QString, tentative)]
        #[qproperty(f32, level)]
        #[qproperty(bool, silent)]
        #[qproperty(i32, elapsed)]
        #[qproperty(QString, output)]
        #[qproperty(QString, notice)]
        #[qproperty(QString, models_json)]
        #[qproperty(QString, download_notice)]
        #[qproperty(QString, language)]
        #[qproperty(QString, words)]
        #[qproperty(i32, card)]
        #[qproperty(QString, cards_json)]
        #[qproperty(bool, card_missing)]
        #[qproperty(i32, silence)]
        #[qproperty(bool, sounds)]
        type DictationView = super::DictationViewRust;
    }

    impl cxx_qt::Threading for DictationView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn cancel(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn finish(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn choose_enabled(self: Pin<&mut DictationView>, on: bool);
        #[qinvokable]
        fn choose_silence(self: Pin<&mut DictationView>, seconds: i32);
        #[qinvokable]
        fn choose_sounds(self: Pin<&mut DictationView>, on: bool);
        /// The window takes clicks inside this rectangle only, and none at all while it is
        /// empty, so the room around the pill never swallows a click meant for what is below.
        #[qinvokable]
        unsafe fn take_clicks(
            self: Pin<&mut DictationView>,
            window: *mut QWindow,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        );
        #[qinvokable]
        fn survey(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn download(self: Pin<&mut DictationView>, id: &QString);
        #[qinvokable]
        fn cancel_download(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn delete_model(self: Pin<&mut DictationView>, id: &QString);
        #[qinvokable]
        fn use_model(self: Pin<&mut DictationView>, id: &QString);
        #[qinvokable]
        fn choose_language(self: Pin<&mut DictationView>, code: &QString);
        #[qinvokable]
        fn choose_words(self: Pin<&mut DictationView>, text: &QString);
        #[qinvokable]
        fn choose_card(self: Pin<&mut DictationView>, index: i32);

        /// Dictation was asked for with no model to dictate with.
        #[qsignal]
        #[cxx_name = "modelWanted"]
        fn model_wanted(self: Pin<&mut DictationView>);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::DictationView>>> = Mutex::new(None);

#[derive(Default)]
pub struct DictationViewRust {
    phase: i32,
    settled: QString,
    tentative: QString,
    level: f32,
    silent: bool,
    elapsed: i32,
    output: QString,
    notice: QString,
    models_json: QString,
    download_notice: QString,
    language: QString,
    words: QString,
    card: i32,
    cards_json: QString,
    card_missing: bool,
    silence: i32,
    sounds: bool,
}

const LANGUAGES: [&str; 3] = ["es", "en", "auto"];

/// The numbering the pill reads. Written out rather than cast so reordering the enum cannot
/// quietly change what QML sees.
fn number(phase: Phase) -> i32 {
    match phase {
        Phase::Off => 0,
        Phase::Idle => 1,
        Phase::Loading => 2,
        Phase::Listening => 3,
        Phase::Thinking => 4,
        Phase::Pasted => 5,
        Phase::Copied => 6,
        Phase::NoModel => 7,
        Phase::Failed => 8,
        Phase::Muted => 9,
    }
}

impl qobject::DictationView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
        let (language, words, card, silence, sounds) = settings::read(|prefs| {
            (
                prefs.text(settings::DICTATION_LANGUAGE, settings::DICTATION_LANGUAGE_DEFAULT),
                dictation_state::words_in(prefs).join(", "),
                prefs.integer(settings::DICTATION_CARD, settings::DICTATION_CARD_DEFAULT),
                prefs.integer(settings::DICTATION_SILENCE, settings::DICTATION_SILENCE_DEFAULT),
                prefs.bool(settings::DICTATION_SOUNDS, settings::DICTATION_SOUNDS_DEFAULT),
            )
        });
        self.as_mut().set_language(QString::from(&language));
        self.as_mut().set_words(QString::from(&words));
        self.as_mut().set_card(i32::try_from(card).unwrap_or(-1));
        self.as_mut().set_silence(i32::try_from(silence).unwrap_or(0));
        self.as_mut().set_sounds(sounds);
        self.apply(dictation_state::get());
    }

    fn cancel(self: Pin<&mut Self>) {
        dictation_state::send(Command::Cancel);
    }

    fn finish(self: Pin<&mut Self>) {
        dictation_state::send(Command::Finish);
    }

    fn choose_enabled(self: Pin<&mut Self>, on: bool) {
        settings::put_bool(settings::DICTATION_ENABLED, on);
    }

    fn choose_silence(self: Pin<&mut Self>, seconds: i32) {
        let seconds = i64::from(seconds);
        if settings::DICTATION_SILENCES.contains(&seconds)
            && settings::put_integer(settings::DICTATION_SILENCE, seconds)
        {
            self.set_silence(i32::try_from(seconds).unwrap_or(0));
        }
    }

    fn choose_sounds(self: Pin<&mut Self>, on: bool) {
        if settings::put_bool(settings::DICTATION_SOUNDS, on) {
            self.set_sounds(on);
        }
    }

    /// # Safety
    ///
    /// `window` is null or a live window, which QML guarantees for the pill passing itself.
    unsafe fn take_clicks(
        self: Pin<&mut Self>,
        window: *mut qobject::QWindow,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) {
        if !window.is_null() {
            unsafe { qobject::take_clicks_within(window, x, y, width, height) };
        }
    }

    fn survey(self: Pin<&mut Self>) {
        if dictation_state::hardware().is_none() {
            dictation_state::send(Command::Survey);
        }
        dictation_state::send(Command::LookElsewhere);
    }

    fn download(self: Pin<&mut Self>, id: &QString) {
        if let Some(id) = catalogued(id) {
            dictation_state::send(Command::Download(id));
        }
    }

    fn cancel_download(self: Pin<&mut Self>) {
        dictation_state::send(Command::CancelDownload);
    }

    fn delete_model(self: Pin<&mut Self>, id: &QString) {
        if let Some(id) = catalogued(id) {
            dictation_state::send(Command::Delete(id));
        }
    }

    fn use_model(self: Pin<&mut Self>, id: &QString) {
        if let Some(id) = catalogued(id) {
            dictation_state::send(Command::Use(id));
        }
    }

    fn choose_language(self: Pin<&mut Self>, code: &QString) {
        let code = code.to_string();
        if LANGUAGES.contains(&code.as_str())
            && settings::put_text(settings::DICTATION_LANGUAGE, &code)
        {
            self.set_language(QString::from(&code));
        }
    }

    fn choose_words(self: Pin<&mut Self>, text: &QString) {
        let words = words_from(&text.to_string());
        if settings::put_texts(settings::DICTATION_WORDS, &words) {
            self.set_words(QString::from(&words.join(", ")));
        }
    }

    fn choose_card(self: Pin<&mut Self>, index: i32) {
        let index = index.max(-1);
        if settings::put_integer(settings::DICTATION_CARD, i64::from(index)) {
            self.set_card(index);
        }
    }

    // The screen goes first and the phase last: the pill picks its screen as the phase shows
    // it, and a layer surface cannot move once mapped.
    fn apply(mut self: Pin<&mut Self>, snapshot: Snapshot) {
        self.as_mut().set_output(QString::from(&snapshot.output));
        self.as_mut().set_notice(QString::from(&snapshot.notice));
        self.as_mut().set_settled(QString::from(&snapshot.settled));
        self.as_mut().set_tentative(QString::from(&snapshot.tentative));
        self.as_mut().set_level(snapshot.level);
        self.as_mut().set_silent(snapshot.silent);
        self.as_mut().set_elapsed(i32::try_from(snapshot.elapsed.as_secs()).unwrap_or(i32::MAX));
        self.as_mut().set_download_notice(QString::from(&snapshot.download_failed));
        let hardware = dictation_state::hardware();
        let recommended = hardware.map(|hardware| {
            let language = self.language().to_string();
            dictation::recommend(hardware.main_memory, hardware.main_memory.is_some(), &language).id
        });
        if let Some(store) = ModelStore::local() {
            let in_use = dictation_state::model();
            let models = rows(
                &store,
                in_use.as_deref(),
                recommended,
                snapshot.download.as_ref(),
                &snapshot.found,
            )
            .to_string();
            if self.models_json().to_string() != models {
                self.as_mut().set_models_json(QString::from(&models));
            }
        }
        let cards = cards_json(hardware.map_or(&[][..], |hardware| &hardware.cards)).to_string();
        if self.cards_json().to_string() != cards {
            self.as_mut().set_cards_json(QString::from(&cards));
        }
        self.as_mut().set_card_missing(hardware.is_some_and(Hardware::card_missing));
        self.as_mut().set_phase(number(snapshot.phase));
    }
}

fn catalogued(id: &QString) -> Option<&'static str> {
    let id = id.to_string();
    CATALOGUE.iter().find(|model| model.id == id).map(|model| model.id)
}

fn label(id: &str) -> &'static str {
    match id {
        "base" => "Base",
        "small" => "Small",
        "medium" => "Medium",
        "turbo-q5" => "Turbo, compressed",
        "turbo" => "Turbo",
        "large-v3" => "Large",
        _ => "Model",
    }
}

fn size_text(bytes: u64) -> String {
    const MB: f64 = 1_000_000.0;
    let megabytes = bytes as f64 / MB;
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1000.0)
    } else {
        format!("{megabytes:.0} MB")
    }
}

fn fraction(held: u64, total: u64) -> f64 {
    if total > 0 { held as f64 / total as f64 } else { 0.0 }
}

/// One row per catalogued model. `progress` is -1 unless that model is downloading, and
/// `found` is -1 unless it was found on disk and is being checked.
fn rows(
    store: &ModelStore,
    in_use: Option<&Path>,
    recommended: Option<&str>,
    download: Option<&(String, u64, u64)>,
    found: &[(String, u64, u64)],
) -> Value {
    CATALOGUE
        .iter()
        .map(|model| {
            let progress = match download {
                Some((id, held, total)) if id == model.id && *total > 0 => fraction(*held, *total),
                _ => -1.0,
            };
            let found = found
                .iter()
                .find(|(id, _, _)| id == model.id)
                .map_or(-1.0, |(_, hashed, total)| fraction(*hashed, *total));
            json!({
                "id": model.id,
                "label": label(model.id),
                "size": size_text(model.bytes),
                "installed": store.holds(model),
                "inUse": in_use == Some(store.path(model).as_path()),
                "recommended": recommended == Some(model.id),
                "progress": progress,
                "found": found,
            })
        })
        .collect()
}

fn cards_json(cards: &[Card]) -> Value {
    cards.iter().map(|card| json!({ "label": card.description, "value": card.index })).collect()
}

fn words_from(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

/// Every press with no model opens the settings on dictation, so a section closed since the
/// last press opens again; the phase alone would not change on a repeat.
pub fn want_model() {
    if let Ok(view) = VIEW.lock()
        && let Some(thread) = view.as_ref()
    {
        let _ = thread.queue(|view| view.model_wanted());
    }
    crate::panel::open_settings();
}

pub fn publish() {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    if let Some(thread) = view.as_ref() {
        let _ = thread.queue(|view| view.apply(dictation_state::get()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row<'a>(rows: &'a Value, id: &str) -> &'a Value {
        rows.as_array().unwrap().iter().find(|row| row["id"] == id).unwrap()
    }

    #[test]
    fn a_model_is_installed_only_at_its_published_size() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::at(dir.path().to_owned());
        let small = CATALOGUE.iter().find(|model| model.id == "small").unwrap();
        std::fs::File::create(store.path(small)).unwrap().set_len(small.bytes).unwrap();
        std::fs::write(dir.path().join("ggml-base.bin"), b"cut short").unwrap();
        let rows = rows(&store, Some(&store.path(small)), Some("turbo"), None, &[]);
        assert_eq!(rows.as_array().unwrap().len(), CATALOGUE.len());
        assert_eq!(row(&rows, "small")["installed"], true);
        assert_eq!(row(&rows, "small")["inUse"], true);
        assert_eq!(row(&rows, "base")["installed"], false);
        assert_eq!(row(&rows, "turbo")["recommended"], true);
        assert_eq!(row(&rows, "small")["recommended"], false);
    }

    #[test]
    fn only_the_downloading_model_shows_progress() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::at(dir.path().to_owned());
        let rows = rows(&store, None, None, Some(&("medium".to_owned(), 25, 100)), &[]);
        assert_eq!(row(&rows, "medium")["progress"], 0.25);
        assert_eq!(row(&rows, "small")["progress"], -1.0);
        assert_eq!(row(&rows, "medium")["inUse"], false);
    }

    #[test]
    fn a_model_being_checked_shows_how_far_the_check_got() {
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::at(dir.path().to_owned());
        let found = [("small".to_owned(), 50, 200), ("base".to_owned(), 0, 100)];
        let rows = rows(&store, None, None, None, &found);
        assert_eq!(row(&rows, "small")["found"], 0.25);
        assert_eq!(row(&rows, "base")["found"], 0.0);
        assert_eq!(row(&rows, "turbo")["found"], -1.0);
        assert_eq!(row(&rows, "small")["progress"], -1.0);
    }

    #[test]
    fn sizes_read_in_decimal_units() {
        assert_eq!(size_text(487_601_967), "488 MB");
        assert_eq!(size_text(1_624_555_275), "1.6 GB");
    }

    #[test]
    fn words_are_split_on_commas_and_trimmed() {
        assert_eq!(words_from(" Kavverna, Claude Code,,  "), ["Kavverna", "Claude Code"]);
        assert!(words_from("").is_empty());
    }

    /// The numbers DictationCapsule.qml names and DictationPill.qml shows.
    const SHOWN_BY_THE_PILL: [i32; 6] = [2, 3, 4, 5, 6, 9];

    #[test]
    fn the_pill_shows_exactly_the_phases_of_a_dictation_in_progress() {
        let shown = [
            Phase::Loading,
            Phase::Listening,
            Phase::Thinking,
            Phase::Pasted,
            Phase::Copied,
            Phase::Muted,
        ];
        assert_eq!(shown.map(number), SHOWN_BY_THE_PILL);
        for phase in [Phase::Off, Phase::Idle, Phase::NoModel, Phase::Failed] {
            assert!(!SHOWN_BY_THE_PILL.contains(&number(phase)), "{phase:?}");
        }
    }
}
