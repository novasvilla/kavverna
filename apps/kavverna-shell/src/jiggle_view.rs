use crate::command::{self, Command};
use crate::jiggle_state::{self, JiggleState};
use crate::settings;
use cxx_qt::Threading;
use cxx_qt_lib::QString;
use std::sync::Mutex;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, mouse_jiggle)]
        #[qproperty(i32, jiggle_shortest)]
        #[qproperty(i32, jiggle_longest)]
        #[qproperty(i32, jiggle_activity)]
        #[qproperty(i32, jiggle_keystroke)]
        #[qproperty(bool, jiggle_available)]
        #[qproperty(QString, jiggle_status)]
        type JiggleView = super::JiggleViewRust;
    }

    impl cxx_qt::Threading for JiggleView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut JiggleView>);
        #[qinvokable]
        fn report_screen(self: Pin<&mut JiggleView>, width: i32, height: i32);
        #[qinvokable]
        fn choose_mouse_jiggle(self: Pin<&mut JiggleView>, jiggle: bool);
        #[qinvokable]
        fn choose_jiggle_shortest(self: Pin<&mut JiggleView>, minutes: i32);
        #[qinvokable]
        fn choose_jiggle_longest(self: Pin<&mut JiggleView>, minutes: i32);
        #[qinvokable]
        fn choose_jiggle_activity(self: Pin<&mut JiggleView>, activity: i32);
        #[qinvokable]
        fn choose_jiggle_keystroke(self: Pin<&mut JiggleView>, keystroke: i32);
        #[qinvokable]
        fn nudge_now(self: Pin<&mut JiggleView>);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::JiggleView>>> = Mutex::new(None);

pub struct JiggleViewRust {
    mouse_jiggle: bool,
    jiggle_shortest: i32,
    jiggle_longest: i32,
    jiggle_activity: i32,
    jiggle_keystroke: i32,
    jiggle_available: bool,
    jiggle_status: QString,
}

fn stored_number(key: &str, default: i64, fallback: i32) -> i32 {
    i32::try_from(settings::integer_at(key, default)).unwrap_or(fallback)
}

impl Default for JiggleViewRust {
    fn default() -> Self {
        Self {
            mouse_jiggle: settings::bool_at(settings::MOUSE_JIGGLE, settings::MOUSE_JIGGLE_DEFAULT),
            jiggle_shortest: stored_number(
                settings::JIGGLE_SHORTEST,
                settings::JIGGLE_SHORTEST_DEFAULT,
                2,
            ),
            jiggle_longest: stored_number(
                settings::JIGGLE_LONGEST,
                settings::JIGGLE_LONGEST_DEFAULT,
                7,
            ),
            jiggle_activity: stored_number(
                settings::JIGGLE_ACTIVITY,
                settings::JIGGLE_ACTIVITY_DEFAULT,
                0,
            ),
            jiggle_keystroke: stored_number(
                settings::JIGGLE_KEYSTROKE,
                settings::JIGGLE_KEYSTROKE_DEFAULT,
                0,
            ),
            jiggle_available: keep_awake::MouseJiggle::is_available(),
            jiggle_status: QString::from("Off"),
        }
    }
}

fn describe(state: JiggleState) -> String {
    if !state.running {
        return "Off".into();
    }

    let waiting = state.waiting_seconds / 60;
    match state.seconds_until_next {
        Some(seconds) if seconds >= 60 => {
            format!(
                "Next in {}m {:02}s of {waiting}m  ·  {} so far",
                seconds / 60,
                seconds % 60,
                state.nudges
            )
        }
        Some(seconds) => format!("Next in {seconds}s of {waiting}m  ·  {} so far", state.nudges),
        None => "Starting".into(),
    }
}

impl qobject::JiggleView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
    }

    fn report_screen(self: Pin<&mut Self>, width: i32, height: i32) {
        jiggle_state::set_screen(width, height);
    }

    fn choose_mouse_jiggle(mut self: Pin<&mut Self>, jiggle: bool) {
        settings::put_bool(settings::MOUSE_JIGGLE, jiggle);
        self.as_mut().set_mouse_jiggle(jiggle);
    }

    /// The two ends are kept apart, since a range that collapses gives a fixed rhythm again.
    fn choose_jiggle_shortest(mut self: Pin<&mut Self>, minutes: i32) {
        settings::put_integer(settings::JIGGLE_SHORTEST, i64::from(minutes));
        self.as_mut().set_jiggle_shortest(minutes);

        if *self.jiggle_longest() < minutes {
            self.as_mut().choose_jiggle_longest(minutes);
        }
    }

    fn choose_jiggle_longest(mut self: Pin<&mut Self>, minutes: i32) {
        settings::put_integer(settings::JIGGLE_LONGEST, i64::from(minutes));
        self.as_mut().set_jiggle_longest(minutes);

        if *self.jiggle_shortest() > minutes {
            settings::put_integer(settings::JIGGLE_SHORTEST, i64::from(minutes));
            self.as_mut().set_jiggle_shortest(minutes);
        }
    }

    fn choose_jiggle_activity(mut self: Pin<&mut Self>, activity: i32) {
        settings::put_integer(settings::JIGGLE_ACTIVITY, i64::from(activity));
        self.as_mut().set_jiggle_activity(activity);
    }

    fn choose_jiggle_keystroke(mut self: Pin<&mut Self>, keystroke: i32) {
        settings::put_integer(settings::JIGGLE_KEYSTROKE, i64::from(keystroke));
        self.as_mut().set_jiggle_keystroke(keystroke);
    }

    fn nudge_now(self: Pin<&mut Self>) {
        command::send(Command::NudgeNow);
    }
}

/// Goes out with every keep-awake publish: the jiggle runs on the same thread and tick.
pub fn publish(state: JiggleState) {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    if let Some(thread) = view.as_ref() {
        let _ = thread.queue(move |mut view| {
            view.as_mut().set_jiggle_status(QString::from(&describe(state)));
        });
    }
}
