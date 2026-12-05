use crate::quick_toggles_state::{self, Command};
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
        #[qproperty(bool, dark)]
        #[qproperty(bool, night_light_available)]
        #[qproperty(bool, night_light)]
        #[qproperty(QString, removable)]
        #[qproperty(bool, ejecting)]
        #[qproperty(QString, eject_refusal)]
        type QuickTogglesView = super::QuickTogglesViewRust;
    }

    impl cxx_qt::Threading for QuickTogglesView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut QuickTogglesView>);
        #[qinvokable]
        fn choose_dark(self: Pin<&mut QuickTogglesView>, on: bool);
        #[qinvokable]
        fn choose_night_light(self: Pin<&mut QuickTogglesView>, on: bool);
        #[qinvokable]
        fn lock_screen(self: Pin<&mut QuickTogglesView>);
        #[qinvokable]
        fn screens_off(self: Pin<&mut QuickTogglesView>);
        #[qinvokable]
        fn eject(self: Pin<&mut QuickTogglesView>);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::QuickTogglesView>>> = Mutex::new(None);

#[derive(Default)]
pub struct QuickTogglesViewRust {
    dark: bool,
    night_light_available: bool,
    night_light: bool,
    removable: QString,
    ejecting: bool,
    eject_refusal: QString,
}

impl qobject::QuickTogglesView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
        self.apply(quick_toggles_state::get());
    }

    /// Shown at once; the next snapshot says whether the desktop followed.
    fn choose_dark(mut self: Pin<&mut Self>, on: bool) {
        self.as_mut().set_dark(on);
        quick_toggles_state::send(Command::Dark(on));
    }

    fn choose_night_light(mut self: Pin<&mut Self>, on: bool) {
        self.as_mut().set_night_light(on);
        quick_toggles_state::send(Command::NightLight(on));
    }

    fn lock_screen(self: Pin<&mut Self>) {
        quick_toggles_state::send(Command::Lock);
    }

    fn screens_off(self: Pin<&mut Self>) {
        quick_toggles_state::send(Command::ScreensOff);
    }

    fn eject(self: Pin<&mut Self>) {
        quick_toggles_state::send(Command::Eject);
    }

    fn apply(mut self: Pin<&mut Self>, snapshot: quick_toggles_state::Snapshot) {
        self.as_mut().set_dark(snapshot.dark);
        self.as_mut().set_night_light_available(snapshot.night_light.available);
        self.as_mut().set_night_light(snapshot.night_light.on);
        self.as_mut().set_removable(QString::from(&snapshot.removable.join(", ")));
        self.as_mut().set_ejecting(snapshot.ejecting);
        self.as_mut().set_eject_refusal(QString::from(snapshot.eject_refusal));
    }
}

pub fn publish() {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    if let Some(thread) = view.as_ref() {
        let _ = thread.queue(|view| view.apply(quick_toggles_state::get()));
    }
}
