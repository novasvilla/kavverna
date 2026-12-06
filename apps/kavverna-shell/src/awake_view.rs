use crate::command::{self, Command};
use crate::settings;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use keep_awake::{Hold, format_duration};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, awake)]
        #[qproperty(QString, awake_summary)]
        #[qproperty(bool, allow_display_sleep)]
        #[qproperty(bool, restore_on_start)]
        #[qproperty(i32, default_minutes)]
        #[qproperty(bool, middle_click_toggle)]
        #[qproperty(bool, timed)]
        #[qproperty(i32, hold_preset)]
        type AwakeView = super::AwakeViewRust;
    }

    impl cxx_qt::Threading for AwakeView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut AwakeView>);
        #[qinvokable]
        fn toggle_awake(self: Pin<&mut AwakeView>);
        #[qinvokable]
        fn keep_awake_minutes(self: Pin<&mut AwakeView>, minutes: i32);
        #[qinvokable]
        fn extend_minutes(self: Pin<&mut AwakeView>, minutes: i32);
        #[qinvokable]
        fn choose_display_sleep(self: Pin<&mut AwakeView>, allow: bool);
        #[qinvokable]
        fn choose_restore_on_start(self: Pin<&mut AwakeView>, restore: bool);
        #[qinvokable]
        fn choose_default_minutes(self: Pin<&mut AwakeView>, minutes: i32);
        #[qinvokable]
        fn choose_middle_click_toggle(self: Pin<&mut AwakeView>, toggle: bool);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::AwakeView>>> = Mutex::new(None);

pub struct AwakeViewRust {
    awake: bool,
    awake_summary: QString,
    allow_display_sleep: bool,
    restore_on_start: bool,
    default_minutes: i32,
    middle_click_toggle: bool,
    timed: bool,
    /// The panel preset the running hold was started from, in minutes, or 0 when it came
    /// from anywhere else or has since been extended. Only the panel knows which button was
    /// pressed; a remaining time cannot say, since every hold counts down past the others.
    hold_preset: i32,
    /// When that preset was pressed and how long it asked for, so a published hold can be
    /// recognised as the preset's own by where it ends.
    preset_started: Option<(Instant, Duration)>,
}

impl Default for AwakeViewRust {
    fn default() -> Self {
        Self {
            awake: false,
            awake_summary: QString::from("Sleep allowed"),
            allow_display_sleep: settings::bool_at(
                settings::ALLOW_DISPLAY_SLEEP,
                settings::ALLOW_DISPLAY_SLEEP_DEFAULT,
            ),
            restore_on_start: settings::bool_at(
                settings::RESTORE_ON_START,
                settings::RESTORE_ON_START_DEFAULT,
            ),
            default_minutes: i32::try_from(settings::integer_at(
                settings::DEFAULT_MINUTES,
                settings::DEFAULT_MINUTES_DEFAULT,
            ))
            .unwrap_or(0),
            middle_click_toggle: settings::bool_at(
                settings::MIDDLE_CLICK_TOGGLE,
                settings::MIDDLE_CLICK_TOGGLE_DEFAULT,
            ),
            timed: false,
            hold_preset: 0,
            preset_started: None,
        }
    }
}

fn summarise(active: bool, remaining: Option<Duration>) -> String {
    match (active, remaining) {
        (false, _) => "Sleep allowed".into(),
        (true, Some(left)) => format!("Awake for {}", format_duration(left)),
        (true, None) => "Awake until switched off".into(),
    }
}

impl qobject::AwakeView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
    }

    /// Switching a hold on starts the default duration, which lights its preset when there is
    /// one; switching it off clears the preset when the release is published.
    fn toggle_awake(mut self: Pin<&mut Self>) {
        if !*self.awake() {
            let minutes = *self.default_minutes();
            self.as_mut().choose_preset(minutes);
        }
        crate::awake_state::toggle();
    }

    fn keep_awake_minutes(mut self: Pin<&mut Self>, minutes: i32) {
        self.as_mut().choose_preset(minutes);
        let seconds = u64::try_from(minutes).unwrap_or(0).saturating_mul(60);
        command::send(Command::Engage(Hold::For(Duration::from_secs(seconds)), settings::scope()));
    }

    fn extend_minutes(mut self: Pin<&mut Self>, minutes: i32) {
        self.as_mut().choose_preset(0);
        let seconds = u64::try_from(minutes).unwrap_or(0).saturating_mul(60);
        command::send(Command::Extend(Duration::from_secs(seconds)));
    }

    fn choose_display_sleep(mut self: Pin<&mut Self>, allow: bool) {
        settings::put_bool(settings::ALLOW_DISPLAY_SLEEP, allow);
        self.as_mut().set_allow_display_sleep(allow);

        if *self.awake() {
            let hold = crate::awake_state::get().remaining.map_or(Hold::Indefinite, Hold::For);
            command::send(Command::Engage(hold, settings::scope()));
        }
    }

    fn choose_restore_on_start(mut self: Pin<&mut Self>, restore: bool) {
        settings::put_bool(settings::RESTORE_ON_START, restore);
        self.as_mut().set_restore_on_start(restore);
    }

    fn choose_default_minutes(mut self: Pin<&mut Self>, minutes: i32) {
        settings::put_integer(settings::DEFAULT_MINUTES, i64::from(minutes));
        self.as_mut().set_default_minutes(minutes);
    }

    fn choose_middle_click_toggle(mut self: Pin<&mut Self>, toggle: bool) {
        settings::put_bool(settings::MIDDLE_CLICK_TOGGLE, toggle);
        self.as_mut().set_middle_click_toggle(toggle);
    }

    /// Lights the preset that started the hold, or none for 0. Nothing is sent from here: the
    /// caller starts or changes the hold itself.
    fn choose_preset(mut self: Pin<&mut Self>, minutes: i32) {
        let length = Duration::from_secs(u64::try_from(minutes).unwrap_or(0).saturating_mul(60));
        self.as_mut().rust_mut().preset_started = (minutes > 0).then(|| (Instant::now(), length));
        self.as_mut().set_hold_preset(minutes.max(0));
    }

    fn apply(mut self: Pin<&mut Self>, active: bool, remaining: Option<Duration>) {
        self.as_mut().set_awake(active);
        self.as_mut().set_timed(active && remaining.is_some());
        if !still_the_preset(self.rust().preset_started, active, remaining, Instant::now()) {
            self.as_mut().choose_preset(0);
        }
        self.as_mut().set_awake_summary(QString::from(&summarise(active, remaining)));
    }
}

/// How long after a preset is pressed a publish may still describe the hold from before it:
/// the awake thread can have sent one just before it read the new command.
const PRESET_SETTLING: Duration = Duration::from_secs(2);
/// How far a hold's end may sit from where its preset put it and still be that preset's hold.
const PRESET_DRIFT: Duration = Duration::from_secs(3);

/// Whether the published hold is still the one a preset started. A hold that ends somewhere
/// else was extended, or replaced from the tray or the remote interface, and no preset stands
/// for it any more.
fn still_the_preset(
    started: Option<(Instant, Duration)>,
    active: bool,
    remaining: Option<Duration>,
    now: Instant,
) -> bool {
    let Some((pressed, length)) = started else {
        return false;
    };
    let settling = now.saturating_duration_since(pressed) < PRESET_SETTLING;
    let ends_where_it_should = active
        && remaining.is_some_and(|left| {
            let wanted = pressed + length;
            let ends = now + left;
            ends.saturating_duration_since(wanted).max(wanted.saturating_duration_since(ends))
                <= PRESET_DRIFT
        });
    ends_where_it_should || settling
}

pub fn publish(active: bool, remaining: Option<Duration>) {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    if let Some(thread) = view.as_ref() {
        let _ = thread.queue(move |view| view.apply(active, remaining));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn a_hold_ending_where_its_preset_put_it_keeps_the_preset() {
        let pressed = Instant::now();
        let later = pressed + Duration::from_secs(600);
        let left = HOUR - Duration::from_secs(600);

        assert!(still_the_preset(Some((pressed, HOUR)), true, Some(left), later));
    }

    #[test]
    fn an_extended_hold_is_no_preset_of_ours() {
        let pressed = Instant::now();
        let later = pressed + Duration::from_secs(600);
        let left = HOUR - Duration::from_secs(600) + Duration::from_secs(900);

        assert!(!still_the_preset(Some((pressed, HOUR)), true, Some(left), later));
    }

    #[test]
    fn the_hold_from_before_the_press_is_forgiven_while_the_press_settles() {
        let pressed = Instant::now();
        let moments_later = pressed + Duration::from_millis(300);

        assert!(still_the_preset(Some((pressed, HOUR)), false, None, moments_later));
        assert!(still_the_preset(Some((pressed, HOUR)), true, Some(2 * HOUR), moments_later));
    }

    #[test]
    fn a_released_hold_clears_the_preset_once_settled() {
        let pressed = Instant::now();
        let later = pressed + Duration::from_secs(10);

        assert!(!still_the_preset(Some((pressed, HOUR)), false, None, later));
    }

    #[test]
    fn a_hold_with_no_end_has_no_preset() {
        let pressed = Instant::now();
        let later = pressed + Duration::from_secs(10);

        assert!(!still_the_preset(Some((pressed, HOUR)), true, None, later));
        assert!(!still_the_preset(None, true, Some(HOUR), later));
    }
}
