use crate::command::{self, Command};
use crate::switch::Running;
use crate::tray::{self, StatusIcon};
use crate::{awake_state, awake_view, jiggle_state, jiggle_view, panel, settings};
use feature_catalog::Feature;
use keep_awake::{Activity, Hold, KeepAwake, Keystroke, MouseJiggle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const TICK: Duration = Duration::from_secs(1);

/// A stop waits for the release this long at most. Past it the bus connections close with the
/// thread, which ends both kinds of hold anyway.
const RELEASE_DEADLINE: Duration = Duration::from_millis(800);

/// What was held when Kavverna last closed is put back once, as it starts, and never again on
/// switching keep awake off and on.
static RESTORED: AtomicBool = AtomicBool::new(false);

/// The loop runs while keep awake or mouse jiggle is on, the jiggle reading its own switch on
/// every tick. Only keep awake is here, so switching the jiggle never drops a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwakeWants {
    pub keep_awake: bool,
}

pub fn start(wants: AwakeWants) -> Option<Running> {
    let (sender, commands) = std::sync::mpsc::channel();
    command::publish(Some(sender));
    Running::spawn("kavverna-awake", stop, move || run(wants, commands))
}

/// Dropping the sender ends the loop, which releases the hold without writing it down, so the
/// next launch with keep awake on still restores it.
fn stop() {
    command::publish(None);
    awake_state::set_hold(false, None);
    jiggle_state::set(jiggle_state::JiggleState::default());
    if panel::is_open() {
        awake_view::publish(false, None);
        jiggle_view::publish(jiggle_state::JiggleState::default());
    }
    tray::show_status(StatusIcon::default());
}

/// The bus connections and their runtime, held only while keep awake is switched on.
struct Holding {
    runtime: tokio::runtime::Runtime,
    keep_awake: KeepAwake,
}

impl Holding {
    fn connect() -> Option<Self> {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(err) => {
                tracing::error!(%err, "keep awake unavailable: no runtime");
                return None;
            }
        };
        match runtime.block_on(KeepAwake::connect()) {
            Ok(keep_awake) => Some(Self { runtime, keep_awake }),
            Err(err) => {
                tracing::error!(%err, "keep awake unavailable: no session bus");
                None
            }
        }
    }

    fn restore_once(&mut self) {
        if RESTORED.swap(true, Ordering::AcqRel)
            || !settings::bool_at(settings::RESTORE_ON_START, settings::RESTORE_ON_START_DEFAULT)
        {
            return;
        }
        match remembered_hold(now_in_seconds()) {
            Some(hold) => {
                let engaging = self.keep_awake.engage(hold, settings::scope());
                if let Err(err) = self.runtime.block_on(engaging) {
                    tracing::error!(%err, "could not restore keep awake on start");
                } else {
                    tracing::info!(?hold, "keep awake restored on start");
                }
            }
            None => tracing::info!("nothing was being held, so nothing to restore"),
        }
    }

    fn release_before_stopping(mut self) {
        if within(&self.runtime, RELEASE_DEADLINE, self.keep_awake.release()).is_none() {
            tracing::warn!("keep awake release did not answer in time, dropping the connection");
        }
    }
}

/// The deadline is set inside the runtime, since a tokio timer made outside one panics.
fn within<T>(
    runtime: &tokio::runtime::Runtime,
    deadline: Duration,
    work: impl std::future::Future<Output = T>,
) -> Option<T> {
    runtime.block_on(async { tokio::time::timeout(deadline, work).await.ok() })
}

/// Runs on its own thread with a current-thread runtime, so neither Qt's event loop nor
/// ksni's has to accommodate it.
fn run(wants: AwakeWants, commands: Receiver<Command>) {
    let mut holding = if wants.keep_awake { Holding::connect() } else { None };
    if let Some(holding) = holding.as_mut() {
        holding.restore_once();
    }

    let (shortest, longest) = jiggle_range();
    let mut jiggle = MouseJiggle::between(shortest, longest);

    // What the panel and the tray were last given. The loop ticks every second for the timers,
    // but most ticks change nothing either of them shows, and each push costs a trip to the Qt
    // thread or a full rebuild of the tray.
    let mut panel_shows: Option<PanelShows> = None;
    let mut tray_shows: Option<StatusIcon> = None;

    loop {
        match commands.recv_timeout(TICK) {
            Ok(Command::NudgeNow) => {
                jiggle.set_screen(jiggle_state::screen());
                let (activity, keystroke) = jiggle_activity();
                jiggle.set_activity(activity, keystroke);
                jiggle.nudge_now();
            }
            // With keep awake off these do nothing and write nothing down, so the remembered
            // hold survives until keep awake is back.
            Ok(Command::Engage(hold, requested)) => {
                if let Some(Holding { runtime, keep_awake }) = holding.as_mut() {
                    if let Err(err) = runtime.block_on(keep_awake.engage(hold, requested)) {
                        tracing::error!(%err, "could not engage keep awake");
                    }
                    remember(keep_awake);
                }
            }
            Ok(Command::Extend(extra)) => {
                if let Some(Holding { keep_awake, .. }) = holding.as_mut() {
                    if keep_awake.extend(extra) {
                        remember(keep_awake);
                    } else {
                        tracing::info!("nothing to extend: no timed hold running");
                    }
                }
            }
            Ok(Command::Release) => {
                if let Some(Holding { runtime, keep_awake }) = holding.as_mut() {
                    runtime.block_on(keep_awake.release());
                    remember(keep_awake);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(Holding { runtime, keep_awake }) = holding.as_mut()
                    && runtime.block_on(keep_awake.expire_if_due())
                {
                    remember(keep_awake);
                    announce_expiry();
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(holding) = holding {
                    holding.release_before_stopping();
                }
                return;
            }
        }

        // A tool in its own right: it runs whenever it is switched on, whether or not sleep
        // is being held off.
        let jiggling = settings::switched_on(Feature::MouseJiggle);
        if jiggling {
            let (shortest, longest) = jiggle_range();
            jiggle.set_range(shortest, longest);
            jiggle.set_screen(jiggle_state::screen());
            let (activity, keystroke) = jiggle_activity();
            jiggle.set_activity(activity, keystroke);
            jiggle.tick();
        } else {
            jiggle.rest();
        }

        let jiggling = jiggle_state::JiggleState {
            running: jiggling,
            nudges: jiggle.nudges(),
            seconds_until_next: jiggle.until_next().map(|left| left.as_secs()),
            waiting_seconds: jiggle.next_interval().as_secs(),
        };
        jiggle_state::set(jiggling);

        let active = holding.as_ref().is_some_and(|held| held.keep_awake.is_active());
        let remaining = holding.as_ref().and_then(|held| held.keep_awake.remaining());

        awake_state::set_hold(active, remaining);

        // A hidden panel is given nothing and forgets what it had, so the first tick after it
        // opens publishes again on top of what the panel took for itself as it opened.
        if panel::is_open() {
            let now = PanelShows::of(active, remaining, jiggling);
            if panel_shows != Some(now) {
                awake_view::publish(active, remaining);
                jiggle_view::publish(jiggling);
                panel_shows = Some(now);
            }
        } else {
            panel_shows = None;
        }

        let showing = StatusIcon::showing(active, remaining);
        // Remembered only once a tray took it: the host can take half a minute to answer.
        if tray_shows != Some(showing) && tray::show_status(showing) {
            tray_shows = Some(showing);
        }
    }
}

/// What the panel's keep awake and jiggle rows show, to the second they show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PanelShows {
    active: bool,
    seconds_left: Option<u64>,
    jiggle: jiggle_state::JiggleState,
}

impl PanelShows {
    fn of(active: bool, remaining: Option<Duration>, jiggle: jiggle_state::JiggleState) -> Self {
        Self { active, seconds_left: remaining.map(|left| left.as_secs()), jiggle }
    }
}

fn now_in_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs() as i64)
        .unwrap_or(0)
}

/// Written whenever the hold changes rather than on every tick, since each write is a file
/// rewritten and a timed hold would otherwise rewrite it once a second for hours.
fn remember(keep_awake: &KeepAwake) {
    let record = record_for(keep_awake.is_active(), keep_awake.remaining(), now_in_seconds());
    settings::put_integer(settings::HOLD_UNTIL, record);
}

fn record_for(active: bool, remaining: Option<Duration>, now: i64) -> i64 {
    match (active, remaining) {
        (false, _) => settings::HOLD_UNTIL_NOTHING,
        (true, None) => settings::HOLD_UNTIL_INDEFINITE,
        (true, Some(left)) => now + left.as_secs() as i64,
    }
}

fn remembered_hold(now: i64) -> Option<Hold> {
    hold_from_record(settings::integer_at(settings::HOLD_UNTIL, settings::HOLD_UNTIL_NOTHING), now)
}

/// What to put back, given what was remembered and what time it is now. A deadline that has
/// already passed is a hold that ended while Kavverna was closed, so nothing is put back: coming
/// home to a machine that stayed awake all night because of a thirty minute hold is worse than
/// losing the hold.
fn hold_from_record(record: i64, now: i64) -> Option<Hold> {
    match record {
        settings::HOLD_UNTIL_NOTHING => None,
        deadline if deadline < 0 => Some(Hold::Indefinite),
        deadline if deadline > now => Some(Hold::For(Duration::from_secs((deadline - now) as u64))),
        _ => None,
    }
}

fn jiggle_activity() -> (Activity, Keystroke) {
    let read = |key, fallback| i32::try_from(settings::integer_at(key, fallback)).unwrap_or(0);

    (
        Activity::from_id(read(settings::JIGGLE_ACTIVITY, settings::JIGGLE_ACTIVITY_DEFAULT)),
        Keystroke::from_id(read(settings::JIGGLE_KEYSTROKE, settings::JIGGLE_KEYSTROKE_DEFAULT)),
    )
}

fn jiggle_range() -> (Duration, Duration) {
    let minutes = |key, fallback| {
        Duration::from_secs(settings::integer_at(key, fallback).max(1).unsigned_abs() * 60)
    };

    (
        minutes(settings::JIGGLE_SHORTEST, settings::JIGGLE_SHORTEST_DEFAULT),
        minutes(settings::JIGGLE_LONGEST, settings::JIGGLE_LONGEST_DEFAULT),
    )
}

fn announce_expiry() {
    let outcome = notify_rust::Notification::new()
        .summary("Keep awake ended")
        .body("Time is up. The machine will sleep normally again.")
        .icon("preferences-system-power-management")
        .appname("Kavverna")
        .show();

    if let Err(err) = outcome {
        tracing::warn!(%err, "could not post the expiry notification");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_release_that_never_answers_is_given_up_on() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

        assert_eq!(within(&runtime, Duration::from_millis(20), std::future::pending::<()>()), None);
        assert_eq!(within(&runtime, RELEASE_DEADLINE, async { 7 }), Some(7));
    }

    #[test]
    fn the_panel_is_given_a_new_second_and_not_a_new_millisecond() {
        let jiggle = jiggle_state::JiggleState::default();
        let at = |millis| PanelShows::of(true, Some(Duration::from_millis(millis)), jiggle);

        assert_eq!(at(61_900), at(61_100));
        assert_ne!(at(61_100), at(60_900));
    }

    #[test]
    fn a_jiggle_countdown_alone_is_worth_publishing() {
        let waiting = |seconds| jiggle_state::JiggleState {
            running: true,
            seconds_until_next: Some(seconds),
            ..Default::default()
        };

        assert_ne!(
            PanelShows::of(false, None, waiting(41)),
            PanelShows::of(false, None, waiting(40))
        );
    }

    #[test]
    fn a_timed_hold_comes_back_with_what_was_left_of_it() {
        let record = record_for(true, Some(Duration::from_secs(1800)), NOW);

        assert_eq!(hold_from_record(record, NOW + 120), Some(Hold::For(Duration::from_secs(1680))));
    }

    #[test]
    fn a_hold_with_no_end_comes_back_the_same_way() {
        let record = record_for(true, None, NOW);

        assert_eq!(hold_from_record(record, NOW + 90_000), Some(Hold::Indefinite));
    }

    #[test]
    fn nothing_held_puts_nothing_back() {
        assert_eq!(hold_from_record(record_for(false, None, NOW), NOW), None);
    }

    #[test]
    fn a_hold_that_ran_out_while_it_was_closed_is_over() {
        let record = record_for(true, Some(Duration::from_secs(1800)), NOW);

        assert_eq!(hold_from_record(record, NOW + 7200), None);
    }
}
