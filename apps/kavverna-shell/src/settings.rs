use feature_catalog::Feature;
use keep_awake::{Hold, Scope};
use preferences::Preferences;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

/// A feature's switch is named once, in the catalogue, so the key that decides whether it runs
/// and the key the settings page writes cannot drift apart.
const fn enable_key(feature: Feature) -> &'static str {
    feature.describe().enable_keys[0]
}

const fn switched_on_by_default(feature: Feature) -> bool {
    feature.describe().switched_on_by_default
}

pub const ALLOW_DISPLAY_SLEEP: &str = "keep-awake.allow-display-sleep";
pub const RESTORE_ON_START: &str = "keep-awake.restore-on-start";
pub const MOUSE_JIGGLE: &str = enable_key(Feature::MouseJiggle);
pub const JIGGLE_SHORTEST: &str = "mouse-jiggle.shortest-minutes";
pub const JIGGLE_LONGEST: &str = "mouse-jiggle.longest-minutes";
pub const JIGGLE_ACTIVITY: &str = "mouse-jiggle.activity";
pub const JIGGLE_KEYSTROKE: &str = "mouse-jiggle.keystroke";
pub const DEFAULT_MINUTES: &str = "keep-awake.default-minutes";
pub const MIDDLE_CLICK_TOGGLE: &str = "keep-awake.middle-click-toggle";
pub const CLIPBOARD_ENABLED: &str = enable_key(Feature::ClipboardHistory);
pub const CLIPBOARD_LIMIT: &str = "clipboard-history.limit";
pub const CLIPBOARD_KEEP_DAYS: &str = "clipboard-history.keep-days";
pub const CLIPBOARD_IMAGES_AND_FILES: &str = "clipboard-history.images-and-files";
pub const CLIPBOARD_SKIP_SENSITIVE: &str = "clipboard-history.skip-sensitive";
pub const CLEAR_AFTER_SECONDS: &str = "clipboard-auto-clear.after-seconds";
pub const CLEAR_ON_SUSPEND: &str = "clipboard-auto-clear.on-suspend";
pub const CLEAR_ON_SCREEN_LOCK: &str = "clipboard-auto-clear.on-screen-lock";
pub const CLEAN_LINKS: &str = enable_key(Feature::CleanUrl);
/// Custom URL rules and disabled rule identities use `scope<TAB>parameter`. `*` is global.
pub const CLEAN_URL_ADDED_RULES: &str = "clean-url.added-rules";
pub const CLEAN_URL_DISABLED_RULES: &str = "clean-url.disabled-rules";
/// `node.name` of the input to come back to, which is what survives a restart. Empty for none.
pub const PREFERRED_INPUT: &str = "microphone-tools.preferred-input";
/// The outputs the switcher moves between. Absent means every output, which is what somebody
/// who has never opened this expects.
pub const OUTPUT_CYCLE: &str = "output-switcher.cycle";
/// Where each application plays: "app key<TAB>device node.name<TAB>description", one entry per
/// routed application. Absent from the list means follow the default.
pub const PLAYBACK_ROUTES: &str = "volume-mixer.routes";
/// The same shape for where each application records from.
pub const RECORDING_ROUTES: &str = "microphone-tools.routes";
pub const APPEARANCE: &str = "appearance";
/// The thin landing strip on the screen edge, the one thing the shelf does at rest.
pub const SHELF_EDGE_STRIP: &str = enable_key(Feature::Shelf);
pub const SHELF_KEEP_ACROSS_RESTARTS: &str = "shelf.keep-across-restarts";
pub const SHELF_REMOVE_AFTER_DROP: &str = "shelf.remove-after-drop";
/// The strip and the shelf live on the right edge unless moved to the left.
pub const SHELF_STRIP_LEFT: &str = "shelf.strip-left";
/// Where the shelf was left, one entry per screen, same shape as the panel's.
pub const SHELF_POSITION: &str = "shelf.position";
/// Which palette dresses the panel. Doubles as the themes feature's enable key: removing the
/// feature applies the torch and leaves the choice waiting here.
pub const THEME: &str = enable_key(Feature::Themes);
pub const DICTATION_ENABLED: &str = enable_key(Feature::Dictation);
/// File name of the chosen model in the model directory. Empty for none chosen.
pub const DICTATION_MODEL: &str = "dictation.model";
pub const DICTATION_LANGUAGE: &str = "dictation.language";
pub const DICTATION_WORDS: &str = "dictation.words";
/// One entry per replacement, "alias<TAB>word".
pub const DICTATION_REPLACEMENTS: &str = "dictation.replacements";
/// The graphics card speech is recognised on, numbered as `dictation::cards` lists them.
pub const DICTATION_CARD: &str = "dictation.card";
/// Seconds without voice after which a hands-free dictation finishes by itself; 0 never.
pub const DICTATION_SILENCE: &str = "dictation.silence";
/// A soft tick when the microphone is ready and another when the take ends.
pub const DICTATION_SOUNDS: &str = "dictation.sounds";
/// Catalogue ids deleted in Kavverna, never adopted again from another app's folder until
/// downloaded on purpose.
pub const DICTATION_MODELS_DECLINED: &str = "dictation.models_declined";
/// Where the panel opens: 0 beside the tray icon, 1 where it was left, 2 the bottom right
/// corner the panel has always used.
pub const PLACEMENT: &str = "placement";
/// The gap between the panel and whatever it hangs off, in logical pixels. Config file only.
pub const PLACEMENT_GAP: &str = "placement.gap";
/// The last tray click that carried real coordinates, so a shortcut or a script opens the
/// panel where the icon was last seen. "screen name<TAB>x<TAB>y".
pub const PLACEMENT_ANCHOR: &str = "placement.anchor";
/// Where the panel was left, one entry per screen, most recent last. Same shape as the anchor.
pub const PLACEMENT_REMEMBERED: &str = "placement.remembered";
/// Whether the panel floats over every window, fullscreen included, the way it always has.
/// Off, it sits on the ordinary panel layer and fullscreen applications cover it.
pub const PANEL_ON_TOP: &str = "panel.on-top";
pub const HOLD_UNTIL: &str = "keep-awake.hold-until";
/// Whether Kavverna looks for new releases. Nothing touches the network while it is off.
pub const UPDATES_ENABLED: &str = "updates.enabled";
/// The cards on the Monitoring page, top to bottom, by the ids in `MONITORING_CARDS`.
pub const MONITORING_CARD_ORDER: &str = "monitoring.card-order";
/// The Monitoring cards folded down to their header line, by the same ids.
pub const MONITORING_COLLAPSED: &str = "monitoring.collapsed-cards";

/// Every card the Monitoring page can show, in the order a fresh install shows them. These ids
/// are written to the settings file, so they are never renamed.
pub const MONITORING_CARDS: [&str; 6] =
    ["processor", "graphics", "network", "storage", "agents", "ports"];
/// The listening ports start folded because opening them scans every socket, which is how that
/// card behaved before folding was remembered.
pub const MONITORING_COLLAPSED_DEFAULT: [&str; 1] = ["ports"];

pub const PANEL_ON_TOP_DEFAULT: bool = true;
pub const UPDATES_ENABLED_DEFAULT: bool = false;
pub const ALLOW_DISPLAY_SLEEP_DEFAULT: bool = true;
pub const RESTORE_ON_START_DEFAULT: bool = false;
pub const MOUSE_JIGGLE_DEFAULT: bool = switched_on_by_default(Feature::MouseJiggle);
pub const JIGGLE_SHORTEST_DEFAULT: i64 = 2;
// One of the values the panel's choices can show, so a fresh install marks its current
// setting instead of lighting nothing.
pub const JIGGLE_LONGEST_DEFAULT: i64 = 5;
pub const JIGGLE_ACTIVITY_DEFAULT: i64 = 0;
pub const JIGGLE_KEYSTROKE_DEFAULT: i64 = 0;
/// Zero means indefinite, matching the duration picker's first entry.
pub const DEFAULT_MINUTES_DEFAULT: i64 = 0;
pub const MIDDLE_CLICK_TOGGLE_DEFAULT: bool = false;

pub const CLIPBOARD_ENABLED_DEFAULT: bool = switched_on_by_default(Feature::ClipboardHistory);
pub const CLIPBOARD_LIMIT_DEFAULT: i64 = 50;
/// Zero keeps entries until the count limit pushes them out, which is how every earlier
/// release behaved.
pub const CLIPBOARD_KEEP_DAYS_DEFAULT: i64 = 0;
/// The ages the panel offers. A write is held to these because a stray number here deletes
/// history, and a hand-edited value is still honoured on read.
pub const CLIPBOARD_KEEP_DAYS_CHOICES: [i64; 5] = [0, 1, 7, 30, 90];
pub const CLIPBOARD_IMAGES_AND_FILES_DEFAULT: bool = true;
pub const CLIPBOARD_SKIP_SENSITIVE_DEFAULT: bool = true;

/// Zero means never. One setting rather than a switch and a number, because a delay of nothing
/// and a delay switched off are the same thing to whoever is reading the page.
pub const CLEAR_AFTER_SECONDS_DEFAULT: i64 = 0;
pub const CLEAR_ON_SUSPEND_DEFAULT: bool = false;
pub const CLEAR_ON_SCREEN_LOCK_DEFAULT: bool = false;

pub const CLEAN_LINKS_DEFAULT: bool = switched_on_by_default(Feature::CleanUrl);

/// 0 follows the desktop, 1 is the cavern, 2 is its mouth. Following is the default because
/// somebody who switched their desktop to light meant it.
pub const APPEARANCE_DEFAULT: i64 = 0;

/// The torch is the look Kavverna has always had, so an absent key changes nothing.
pub const THEME_DEFAULT: &str = "torch";

pub const DICTATION_MODEL_DEFAULT: &str = "";
pub const DICTATION_LANGUAGE_DEFAULT: &str = "es";
/// -1 picks the card automatically.
pub const DICTATION_CARD_DEFAULT: i64 = -1;
pub const DICTATION_SILENCE_DEFAULT: i64 = 5;
pub const DICTATION_SILENCES: [i64; 4] = [0, 3, 5, 10];
pub const DICTATION_SOUNDS_DEFAULT: bool = true;

pub const SHELF_EDGE_STRIP_DEFAULT: bool = switched_on_by_default(Feature::Shelf);
/// Parked items are deliberate; a shelf that forgot them at logout would defeat the parking.
pub const SHELF_KEEP_ACROSS_RESTARTS_DEFAULT: bool = true;
/// A drag something accepted took the item along, so it leaves; a cancelled drag keeps it.
pub const SHELF_REMOVE_AFTER_DROP_DEFAULT: bool = true;
pub const SHELF_STRIP_LEFT_DEFAULT: bool = false;

/// Beside the icon, because the panel belongs to the icon that opened it. Panel bars sit on
/// different edges on different machines, and a corner that suits one is across the desk on
/// another.
pub const PLACEMENT_DEFAULT: i64 = 0;
/// Twelve is the margin the panel kept before placement existed, so the corner mode is the
/// old behaviour exactly.
pub const PLACEMENT_GAP_DEFAULT: i64 = 12;

/// What was being held when Kavverna last had a say. Zero for nothing, negative for a hold with
/// no end, and otherwise the wall clock second the hold runs out at. Wall clock rather than the
/// monotonic one the hold itself uses, because this has to survive the machine being off, and
/// a deadline that passed while it was off is a hold that is over.
pub const HOLD_UNTIL_NOTHING: i64 = 0;
pub const HOLD_UNTIL_INDEFINITE: i64 = -1;

/// Sits above a feature's own switch. Removing one hides it everywhere and stops it starting
/// next time, and never touches its enable keys, so putting it back restores what it was set to
/// do rather than a fresh default.
pub fn is_installed(feature: Feature) -> bool {
    read(|prefs| is_installed_in(prefs, feature))
}

pub fn is_installed_in(prefs: &Preferences, feature: Feature) -> bool {
    feature.is_built() && prefs.bool(&feature.availability_key(), feature.installed_by_default())
}

/// Installed and its switch on. Themes has no switch to read, its key being the palette chosen,
/// so being installed is all it takes.
pub fn switched_on_in(prefs: &Preferences, feature: Feature) -> bool {
    is_installed_in(prefs, feature)
        && (feature == Feature::Themes
            || prefs.bool(enable_key(feature), switched_on_by_default(feature)))
}

pub fn switched_on(feature: Feature) -> bool {
    read(|prefs| switched_on_in(prefs, feature))
}

/// A shared service belongs to more than one feature, so it runs while any of them is here.
pub fn any_installed(features: &[Feature]) -> bool {
    features.iter().copied().any(is_installed)
}

/// Refused for Themes, whose key holds the palette chosen rather than a switch.
pub fn set_switched_on(feature: Feature, on: bool) -> bool {
    feature != Feature::Themes && put_bool(enable_key(feature), on)
}

pub fn set_installed(feature: Feature, installed: bool) -> bool {
    put_bool(&feature.availability_key(), installed)
}

fn known_card(id: &str) -> Option<&'static str> {
    MONITORING_CARDS.iter().copied().find(|card| *card == id)
}

/// The stored order made whole: an id this build does not know is dropped, a repeat is dropped,
/// and a card the list leaves out joins the end in its default place, so neither a card added
/// by a later release nor a hand-edited file can make a card disappear.
pub fn card_order_from(stored: Option<&[String]>) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = Vec::with_capacity(MONITORING_CARDS.len());
    for card in stored.unwrap_or_default().iter().filter_map(|id| known_card(id)) {
        if !order.contains(&card) {
            order.push(card);
        }
    }
    for card in MONITORING_CARDS {
        if !order.contains(&card) {
            order.push(card);
        }
    }
    order
}

/// Absent means never chosen, which folds what folds by default. A stored list is taken as
/// it is, less unknown ids and repeats, so unfolding the ports card is remembered too.
pub fn collapsed_cards_from(stored: Option<&[String]>) -> Vec<&'static str> {
    let Some(stored) = stored else {
        return MONITORING_COLLAPSED_DEFAULT.to_vec();
    };
    let mut folded: Vec<&'static str> = Vec::new();
    for card in stored.iter().filter_map(|id| known_card(id)) {
        if !folded.contains(&card) {
            folded.push(card);
        }
    }
    folded
}

/// `card` taken out and put back in front of `before`, or at the end when `before` is not a
/// card. Moving a card in front of itself changes nothing.
pub fn card_placed(order: &[&'static str], card: &str, before: &str) -> Vec<&'static str> {
    let Some(card) = known_card(card) else {
        return order.to_vec();
    };
    if card == before {
        return order.to_vec();
    }
    let mut placed: Vec<&'static str> = order.iter().copied().filter(|id| *id != card).collect();
    let at = placed.iter().position(|id| *id == before).unwrap_or(placed.len());
    placed.insert(at, card);
    placed
}

pub fn card_order() -> Vec<&'static str> {
    card_order_from(texts_at(MONITORING_CARD_ORDER).as_deref())
}

pub fn collapsed_cards() -> Vec<&'static str> {
    collapsed_cards_from(texts_at(MONITORING_COLLAPSED).as_deref())
}

/// The setting resolved into a hold. Read from here by the panel switch, the tray menu and
/// anything else that starts a hold without being told how long for, so the three cannot
/// disagree about what the default duration means.
pub fn default_hold() -> Hold {
    match integer_at(DEFAULT_MINUTES, DEFAULT_MINUTES_DEFAULT) {
        0 => Hold::Indefinite,
        minutes => Hold::For(std::time::Duration::from_secs(minutes.unsigned_abs() * 60)),
    }
}

/// The setting resolved into how much a hold covers. Everything that starts one reads it from
/// here rather than from a copy of its own: the panel used to answer from a property it held,
/// which is a second source of the same truth waiting to disagree.
pub fn scope() -> Scope {
    if bool_at(ALLOW_DISPLAY_SLEEP, ALLOW_DISPLAY_SLEEP_DEFAULT) {
        Scope::SystemOnly
    } else {
        Scope::SystemAndDisplay
    }
}

static STORE: Mutex<Option<Preferences>> = Mutex::new(None);

/// Raised by every write that reached the disk. A thread that polls can then rebuild what it
/// derives from the settings only when they moved, rather than once a tick.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

// Guards nothing but the wait, so a write landing between the check and the sleep is not
// missed. Never held while taking `STORE`.
static CHANGES: Mutex<()> = Mutex::new(());
static CHANGED: Condvar = Condvar::new();

fn changed() {
    GENERATION.fetch_add(1, Ordering::Release);
    let _held = CHANGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    CHANGED.notify_all();
}

/// Wakes everything that follows the settings without writing anything, for a change that
/// lives outside the file: standing aside for a new version.
pub fn nudge() {
    changed();
}

/// Blocks until a write has moved the settings past `seen`, and answers where they are now.
pub fn wait_for_change(seen: u64) -> u64 {
    let mut held = CHANGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    while generation() == seen {
        held = CHANGED.wait(held).unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    generation()
}

/// Several reads under one lock, for a decision that has to see one consistent state. The
/// closure must not call back into this module, since the lock is held while it runs.
pub fn read<T>(look: impl FnOnce(&Preferences) -> T) -> T {
    look(&*store().get_or_insert_with(Preferences::load))
}

fn store() -> MutexGuard<'static, Option<Preferences>> {
    let mut guard = STORE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.is_none() {
        *guard = Some(Preferences::load());
    }
    guard
}

pub fn bool_at(key: &str, fallback: bool) -> bool {
    store().as_ref().map_or(fallback, |prefs| prefs.bool(key, fallback))
}

pub fn can_save() -> bool {
    store().as_ref().is_some_and(Preferences::can_save)
}

pub fn integer_at(key: &str, fallback: i64) -> i64 {
    store().as_ref().map_or(fallback, |prefs| prefs.integer(key, fallback))
}

pub fn put_bool(key: &str, value: bool) -> bool {
    update(|prefs| holds_bool(prefs, key, value), |prefs| prefs.set_bool(key, value))
}

pub fn put_integer(key: &str, value: i64) -> bool {
    update(|prefs| holds_integer(prefs, key, value), |prefs| prefs.set_integer(key, value))
}

pub fn text_at(key: &str, fallback: &str) -> String {
    store().as_ref().map_or_else(|| fallback.to_owned(), |prefs| prefs.text(key, fallback))
}

pub fn put_text(key: &str, value: &str) -> bool {
    update(|prefs| holds_text(prefs, key, value), |prefs| prefs.set_text(key, value))
}

pub fn texts_at(key: &str) -> Option<Vec<String>> {
    store().as_ref().and_then(|prefs| prefs.texts(key))
}

pub fn put_texts(key: &str, values: &[String]) -> bool {
    update(|prefs| holds_texts(prefs, key, values), |prefs| prefs.set_texts(key, values))
}

// Each probe asks under two different fallbacks, since an absent key answers with whichever
// fallback it is given and must still be written: absent means "never chosen", which is not
// the same as having chosen the default.

fn holds_bool(prefs: &Preferences, key: &str, value: bool) -> bool {
    prefs.bool(key, !value) == value
}

fn holds_integer(prefs: &Preferences, key: &str, value: i64) -> bool {
    prefs.integer(key, i64::MIN) == value && prefs.integer(key, i64::MAX) == value
}

fn holds_text(prefs: &Preferences, key: &str, value: &str) -> bool {
    prefs.text(key, "") == value && prefs.text(key, "\u{0}") == value
}

fn holds_texts(prefs: &Preferences, key: &str, values: &[String]) -> bool {
    prefs.texts(key).is_some_and(|held| held == values)
}

/// A write that would change nothing is skipped and counts as saved. Most of these arrive on
/// the Qt thread, and rewriting and syncing the whole file there for nothing stalls the
/// interface.
fn update(holds: impl FnOnce(&Preferences) -> bool, change: impl FnOnce(&mut Preferences)) -> bool {
    let mut guard = store();
    let Some(current) = guard.as_ref() else { return false };
    if holds(current) {
        return true;
    }
    let mut candidate = current.clone();
    if !candidate.can_save() {
        tracing::error!(path = %candidate.path().display(), "settings cannot be saved");
        return false;
    }
    change(&mut candidate);
    if let Err(err) = candidate.save() {
        tracing::error!(%err, path = %candidate.path().display(), "settings not saved");
        return false;
    }
    *guard = Some(candidate);
    changed();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Never saved: the path sits under a directory that does not exist.
    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    #[test]
    fn dictation_sounds_are_on_until_switched_off() {
        let mut prefs = blank();
        assert!(prefs.bool(DICTATION_SOUNDS, DICTATION_SOUNDS_DEFAULT));
        prefs.set_bool(DICTATION_SOUNDS, false);
        assert!(!prefs.bool(DICTATION_SOUNDS, DICTATION_SOUNDS_DEFAULT));
        assert_eq!(DICTATION_SOUNDS, "dictation.sounds");
    }

    #[test]
    fn an_absent_key_is_never_taken_for_its_default() {
        let prefs = blank();

        assert!(!holds_bool(&prefs, "k", false));
        assert!(!holds_bool(&prefs, "k", true));
        assert!(!holds_integer(&prefs, "k", 0));
        assert!(!holds_text(&prefs, "k", ""));
        assert!(!holds_texts(&prefs, "k", &[]));
    }

    #[test]
    fn a_stored_value_holds_and_a_different_one_does_not() {
        let mut prefs = blank();
        prefs.set_bool("b", false);
        prefs.set_integer("i", i64::MIN);
        prefs.set_text("t", "");
        prefs.set_texts("l", &[]);

        assert!(holds_bool(&prefs, "b", false));
        assert!(!holds_bool(&prefs, "b", true));
        assert!(holds_integer(&prefs, "i", i64::MIN));
        assert!(!holds_integer(&prefs, "i", 0));
        assert!(holds_text(&prefs, "t", ""));
        assert!(!holds_text(&prefs, "t", "x"));
        assert!(holds_texts(&prefs, "l", &[]));
        assert!(!holds_texts(&prefs, "l", &["x".to_owned()]));
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn the_monitoring_page_starts_with_the_processor() {
        assert_eq!(
            card_order_from(None),
            ["processor", "graphics", "network", "storage", "agents", "ports"]
        );
    }

    #[test]
    fn a_stored_order_never_hides_a_card() {
        let stored = ids(&["ports", "weather", "agents", "ports", "processor"]);
        assert_eq!(
            card_order_from(Some(&stored)),
            ["ports", "agents", "processor", "graphics", "network", "storage"]
        );
        assert_eq!(card_order_from(Some(&[])), MONITORING_CARDS);
    }

    #[test]
    fn folded_cards_default_to_the_ports_and_keep_what_was_chosen() {
        assert_eq!(collapsed_cards_from(None), ["ports"]);
        assert!(collapsed_cards_from(Some(&[])).is_empty());
        let stored = ids(&["agents", "weather", "agents", "graphics"]);
        assert_eq!(collapsed_cards_from(Some(&stored)), ["agents", "graphics"]);
    }

    #[test]
    fn a_card_lands_in_front_of_the_one_it_was_dropped_on() {
        let order = card_order_from(None);
        assert_eq!(
            card_placed(&order, "agents", "processor"),
            ["agents", "processor", "graphics", "network", "storage", "ports"]
        );
        assert_eq!(
            card_placed(&order, "processor", "storage"),
            ["graphics", "network", "processor", "storage", "agents", "ports"]
        );
        assert_eq!(
            card_placed(&order, "processor", ""),
            ["graphics", "network", "storage", "agents", "ports", "processor"]
        );
        assert_eq!(card_placed(&order, "storage", "storage"), order);
        assert_eq!(card_placed(&order, "weather", "processor"), order);
    }

    fn built() -> impl Iterator<Item = Feature> {
        use strum::IntoEnumIterator;
        Feature::iter().filter(|feature| feature.is_built())
    }

    #[test]
    fn an_absent_key_reads_as_its_default() {
        let prefs = blank();
        for feature in built() {
            let expected = feature == Feature::Themes || switched_on_by_default(feature);
            assert_eq!(switched_on_in(&prefs, feature), expected, "{}", feature.id());
        }
    }

    #[test]
    fn every_bool_enable_key_switches_its_utility_off() {
        for feature in built().filter(|feature| *feature != Feature::Themes) {
            let mut prefs = blank();
            prefs.set_bool(enable_key(feature), false);
            assert!(!switched_on_in(&prefs, feature), "{} stayed on", feature.id());
            prefs.set_bool(enable_key(feature), true);
            assert!(switched_on_in(&prefs, feature), "{} stayed off", feature.id());
        }
    }

    #[test]
    fn a_removed_utility_is_off_whatever_its_switch_says() {
        for feature in built() {
            let mut prefs = blank();
            prefs.set_bool(enable_key(feature), true);
            prefs.set_bool(&feature.availability_key(), false);
            assert!(!switched_on_in(&prefs, feature), "{} ran while removed", feature.id());
        }
    }

    #[test]
    fn wait_for_change_returns_after_a_write() {
        let seen = generation();
        let writer = std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            changed();
        });

        assert!(wait_for_change(seen) > seen);
        writer.join().unwrap();
    }

    #[test]
    fn a_removed_feature_is_not_installed_whatever_its_switch_says() {
        let mut prefs = blank();
        assert!(is_installed_in(&prefs, Feature::ClipboardHistory));

        prefs.set_bool(&Feature::ClipboardHistory.availability_key(), false);

        assert!(!is_installed_in(&prefs, Feature::ClipboardHistory));
    }
}
