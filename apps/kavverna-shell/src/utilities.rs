//! The one place that names which utility runs on which switch.

use crate::actions::ACTIONS;
use crate::awake_loop::{self, AwakeWants};
use crate::switch::Switch;
use crate::vitals_state::Sampled;
use crate::{
    agent_usage_state, auto_clear, awake_state, awake_view, clipboard_state, clipboard_view,
    dictation_state, dictation_view, guide_state, jiggle_state, jiggle_view, mixer_state,
    mixer_view, process_state, quick_toggles_state, settings, shelf_state, shortcuts, tray,
    updates_state, vitals_state, vitals_view,
};
use feature_catalog::Feature;
use preferences::Preferences;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wants {
    /// One PipeWire session serves the mixer, the output switcher and the microphone tools.
    pub sound: bool,
    /// `None` with both monitors off, which drops the graphics cards' handles and the history.
    pub sampled: Option<Sampled>,
    pub folds: bool,
    pub agents: bool,
    pub awake: Option<AwakeWants>,
    /// Watches suspend and the screen lock for auto clear, on a bus connection of its own.
    pub session_watch: bool,
    /// The switch alone; `serve` also asks for a pacman install before anything is checked.
    pub updates: bool,
    pub quick_toggles: bool,
}

pub fn wants_in(prefs: &Preferences) -> Wants {
    let system = settings::switched_on_in(prefs, Feature::SystemMonitor);
    let network = settings::switched_on_in(prefs, Feature::NetworkMonitor);
    Wants {
        sound: [Feature::VolumeMixer, Feature::OutputSwitcher, Feature::MicrophoneTools]
            .into_iter()
            .any(|feature| settings::switched_on_in(prefs, feature)),
        sampled: (system || network).then_some(Sampled { system, network }),
        folds: system,
        agents: settings::switched_on_in(prefs, Feature::AgentUsage),
        awake: {
            let keep_awake = settings::switched_on_in(prefs, Feature::KeepAwake);
            let jiggle = settings::switched_on_in(prefs, Feature::MouseJiggle);
            (keep_awake || jiggle).then_some(AwakeWants { keep_awake })
        },
        session_watch: settings::switched_on_in(prefs, Feature::ClipboardAutoClear),
        updates: updates_state::switched_on_in(prefs),
        quick_toggles: settings::switched_on_in(prefs, Feature::QuickToggles),
    }
}

/// While a new version is being started and watched, this process runs nothing but the update
/// itself: two clipboard watchers or two dictations would act on the same desktop at once.
static ASIDE: AtomicBool = AtomicBool::new(false);
/// Which parts `serve` started, and which have stopped since standing aside, by `Part` bit.
static STARTED: AtomicU8 = AtomicU8::new(0);
static STOPPED: Mutex<u8> = Mutex::new(0);
static STOPPED_CHANGED: Condvar = Condvar::new();
const STAND_ASIDE_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Switched = 1,
    Clipboard = 2,
    Dictation = 4,
}

pub fn standing_aside() -> bool {
    ASIDE.load(Ordering::SeqCst)
}

/// What the switch thread follows while standing aside: every utility off, only the update
/// left running.
pub fn aside(wants: Wants) -> Wants {
    Wants {
        sound: false,
        sampled: None,
        folds: false,
        agents: false,
        awake: None,
        session_watch: false,
        updates: wants.updates,
        quick_toggles: false,
    }
}

pub fn all_stopped(started: u8, stopped: u8) -> bool {
    started & !stopped == 0
}

/// Called by each part once it holds nothing, while standing aside.
pub fn report_stopped(part: Part) {
    let mut stopped = STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *stopped & part as u8 == 0 {
        *stopped |= part as u8;
        STOPPED_CHANGED.notify_all();
    }
}

/// Stops every utility and the global shortcuts in this process only, writing no setting.
/// False when something had not stopped within the wait.
pub fn stand_aside() -> bool {
    *STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = 0;
    ASIDE.store(true, Ordering::SeqCst);
    settings::nudge();
    shortcuts::stand_down();
    let started = STARTED.load(Ordering::SeqCst);
    let stopped = STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (stopped, _) = STOPPED_CHANGED
        .wait_timeout_while(stopped, STAND_ASIDE_WAIT, |stopped| !all_stopped(started, *stopped))
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    all_stopped(started, *stopped)
}

/// Undoes `stand_aside`, and only that: true when this process had stood aside.
pub fn come_back() -> bool {
    if !ASIDE.swap(false, Ordering::SeqCst) {
        return false;
    }
    settings::nudge();
    shortcuts::resume();
    true
}

/// What the utilities held back while the panel was hidden, pushed in as it shows.
pub fn publish_on_open() {
    let held = awake_state::get();
    awake_view::publish(held.active, held.remaining);
    jiggle_view::publish(jiggle_state::get());
    mixer_view::publish();
    vitals_view::publish();
    vitals_state::wake();
    agent_usage_state::wake();
    quick_toggles_state::send(quick_toggles_state::Command::Refresh);
}

fn spawn_named(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(err) = std::thread::Builder::new().name(name.to_owned()).spawn(run) {
        tracing::error!(%err, thread = name, "no thread to run on");
    }
}

/// Starts every utility; a removed one never starts. The clipboard, dictation and the shelf start
/// once when installed and follow their own settings. The rest follow their switch on a thread of
/// their own, so a utility that takes a while to stop holds up nobody but that thread.
pub fn serve(bus: tokio::runtime::Handle) {
    // Not gated on any one utility: showing the panel is a shortcut in its own right, and the
    // rest are filtered inside against what is installed.
    shortcuts::serve(bus.clone());
    guide_state::serve(bus.clone());

    let clipboard = [
        Feature::ClipboardHistory,
        Feature::ClipboardAutoClear,
        Feature::CleanUrl,
        Feature::ClipboardTransform,
    ];
    STARTED.fetch_or(Part::Switched as u8, Ordering::SeqCst);
    if settings::any_installed(&clipboard) {
        STARTED.fetch_or(Part::Clipboard as u8, Ordering::SeqCst);
        spawn_named("kavverna-clip", || clipboard_state::run(clipboard_view::publish));
    }
    if settings::is_installed(Feature::Dictation) {
        STARTED.fetch_or(Part::Dictation as u8, Ordering::SeqCst);
        spawn_named("kavverna-voice", || dictation_state::run(dictation_view::publish));
    }
    if settings::is_installed(Feature::Shelf) {
        shelf_state::prepare();
    }

    let pacman_install = updates_state::is_pacman_install();
    let spawned = std::thread::Builder::new().name("kavverna-switch".to_owned()).spawn(move || {
        let mut vitals = Switch::new(vitals_state::start);
        let mut folds = Switch::new(|()| process_state::start());
        let mut agents = Switch::new(|()| agent_usage_state::start());
        let mut awake = Switch::new(awake_loop::start);
        let toggles_bus = bus.clone();
        let mut quick_toggles = Switch::new(move |()| quick_toggles_state::start(&toggles_bus));
        let mut session_watch = Switch::new(move |()| auto_clear::start(&bus));
        let mut sound = Switch::new(|()| mixer_state::start());
        let mut updates = Switch::new(|()| updates_state::start());
        let mut seen = settings::generation();
        let mut tray_offers = None;
        loop {
            // Read and released before following, since a utility that stops or starts may
            // read the settings itself.
            let wants = settings::read(wants_in);
            let wants = if standing_aside() { aside(wants) } else { wants };
            vitals.follow(wants.sampled);
            folds.follow(wants.folds.then_some(()));
            agents.follow(wants.agents.then_some(()));
            awake.follow(wants.awake);
            session_watch.follow(wants.session_watch.then_some(()));
            updates.follow(updates_state::runs(wants.updates, pacman_install).then_some(()));
            quick_toggles.follow(wants.quick_toggles.then_some(()));
            // Last, since connecting holds this thread for half a second.
            sound.follow(wants.sound.then_some(()));
            if standing_aside() {
                report_stopped(Part::Switched);
            }
            // The tray keeps its menu until told, and offers only what is ready.
            let offers =
                settings::read(|prefs| ACTIONS.map(|action| action.availability_in(prefs)));
            if tray_offers != Some(offers) && tray::refresh() {
                tray_offers = Some(offers);
            }
            seen = settings::wait_for_change(seen);
        }
    });
    if let Err(err) = spawned {
        tracing::error!(%err, "no thread to start the utilities on");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    fn switch_off(prefs: &mut Preferences, feature: Feature) {
        prefs.set_bool(feature.describe().enable_keys[0], false);
    }

    #[test]
    fn the_sampler_restarts_when_network_monitoring_changes() {
        let mut prefs = blank();
        let both = wants_in(&prefs).sampled;
        assert_eq!(both, Some(Sampled { system: true, network: true }));

        switch_off(&mut prefs, Feature::NetworkMonitor);
        let system_only = wants_in(&prefs).sampled;
        assert_eq!(system_only, Some(Sampled { system: true, network: false }));
        assert_ne!(both, system_only, "a changed pair is what restarts the sampler");

        switch_off(&mut prefs, Feature::SystemMonitor);
        assert_eq!(wants_in(&prefs).sampled, None);
    }

    #[test]
    fn the_folds_go_with_the_system_monitor_alone() {
        let mut prefs = blank();
        assert!(wants_in(&prefs).folds);

        switch_off(&mut prefs, Feature::NetworkMonitor);
        assert!(wants_in(&prefs).folds);

        switch_off(&mut prefs, Feature::SystemMonitor);
        assert!(!wants_in(&prefs).folds);
    }

    #[test]
    fn the_mixer_runs_while_any_sound_utility_is_on() {
        let mut prefs = blank();
        assert!(wants_in(&prefs).sound);

        switch_off(&mut prefs, Feature::VolumeMixer);
        switch_off(&mut prefs, Feature::OutputSwitcher);
        assert!(wants_in(&prefs).sound, "the microphone tools alone keep it");

        switch_off(&mut prefs, Feature::MicrophoneTools);
        assert!(!wants_in(&prefs).sound);

        prefs.set_bool(Feature::OutputSwitcher.describe().enable_keys[0], true);
        assert!(wants_in(&prefs).sound);

        prefs.set_bool(&Feature::OutputSwitcher.availability_key(), false);
        assert!(!wants_in(&prefs).sound, "a removed utility keeps nothing running");
    }

    #[test]
    fn jiggle_alone_keeps_the_awake_loop_without_keep_awake() {
        let mut prefs = blank();
        assert_eq!(wants_in(&prefs).awake, Some(AwakeWants { keep_awake: true }));

        let jiggle = Feature::MouseJiggle.describe().enable_keys[0];
        prefs.set_bool(jiggle, true);
        assert_eq!(
            wants_in(&prefs).awake,
            Some(AwakeWants { keep_awake: true }),
            "switching the jiggle must not restart the loop and drop a hold"
        );

        switch_off(&mut prefs, Feature::KeepAwake);
        assert_eq!(wants_in(&prefs).awake, Some(AwakeWants { keep_awake: false }));

        prefs.set_bool(jiggle, false);
        assert_eq!(wants_in(&prefs).awake, None);
    }

    #[test]
    fn updates_are_off_until_switched_on() {
        let mut prefs = blank();
        assert!(!wants_in(&prefs).updates, "no request leaves the machine by default");

        prefs.set_bool(settings::UPDATES_ENABLED, true);
        assert!(wants_in(&prefs).updates);
    }

    #[test]
    fn standing_aside_stops_every_utility_but_the_update() {
        let mut prefs = blank();
        prefs.set_bool(settings::UPDATES_ENABLED, true);
        prefs.set_bool(Feature::MouseJiggle.describe().enable_keys[0], true);
        let wants = wants_in(&prefs);
        assert!(wants.sound && wants.folds && wants.agents && wants.awake.is_some());
        assert!(wants.quick_toggles);

        let aside = aside(wants);
        assert_eq!(
            aside,
            Wants {
                sound: false,
                sampled: None,
                folds: false,
                agents: false,
                awake: None,
                session_watch: false,
                updates: true,
                quick_toggles: false,
            }
        );
    }

    #[test]
    fn standing_aside_waits_for_every_part_that_was_started() {
        let started = Part::Switched as u8 | Part::Clipboard as u8;
        assert!(!all_stopped(started, 0));
        assert!(!all_stopped(started, Part::Switched as u8));
        assert!(all_stopped(started, started));
        assert!(all_stopped(started, started | Part::Dictation as u8));
        assert!(all_stopped(0, 0));
    }

    #[test]
    fn coming_back_without_standing_aside_does_nothing() {
        assert!(!standing_aside());
        assert!(!come_back());
        assert!(!come_back());
    }

    #[test]
    fn the_quick_toggles_follow_their_switch() {
        let mut prefs = blank();
        assert!(wants_in(&prefs).quick_toggles);

        switch_off(&mut prefs, Feature::QuickToggles);
        assert!(!wants_in(&prefs).quick_toggles);
    }

    #[test]
    fn agent_usage_follows_its_switch() {
        let mut prefs = blank();
        assert!(wants_in(&prefs).agents);

        switch_off(&mut prefs, Feature::AgentUsage);
        assert!(!wants_in(&prefs).agents);
    }
}
