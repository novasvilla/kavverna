use crate::dictation_state::{self, Command, Phase, Snapshot};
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
        #[qproperty(i32, phase)]
        #[qproperty(QString, settled)]
        #[qproperty(QString, tentative)]
        #[qproperty(f32, level)]
        #[qproperty(bool, silent)]
        #[qproperty(i32, elapsed)]
        #[qproperty(QString, output)]
        type DictationView = super::DictationViewRust;
    }

    impl cxx_qt::Threading for DictationView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut DictationView>);
        #[qinvokable]
        fn cancel(self: Pin<&mut DictationView>);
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
}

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
    }
}

impl qobject::DictationView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
        self.apply(dictation_state::get());
    }

    fn cancel(self: Pin<&mut Self>) {
        dictation_state::send(Command::Cancel);
    }

    // The screen goes first and the phase last: the pill picks its screen as the phase shows
    // it, and a layer surface cannot move once mapped.
    fn apply(mut self: Pin<&mut Self>, snapshot: Snapshot) {
        self.as_mut().set_output(QString::from(&snapshot.output));
        self.as_mut().set_settled(QString::from(&snapshot.settled));
        self.as_mut().set_tentative(QString::from(&snapshot.tentative));
        self.as_mut().set_level(snapshot.level);
        self.as_mut().set_silent(snapshot.silent);
        self.as_mut().set_elapsed(i32::try_from(snapshot.elapsed.as_secs()).unwrap_or(i32::MAX));
        self.as_mut().set_phase(number(snapshot.phase));
    }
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

    #[test]
    fn every_shown_phase_sits_in_the_range_the_pill_shows() {
        let shown =
            [Phase::Loading, Phase::Listening, Phase::Thinking, Phase::Pasted, Phase::Copied];
        for phase in shown {
            assert!((2..=6).contains(&number(phase)), "{phase:?}");
        }
        for phase in [Phase::Off, Phase::Idle, Phase::NoModel, Phase::Failed] {
            assert!(!(2..=6).contains(&number(phase)), "{phase:?}");
        }
    }
}
