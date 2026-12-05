use crate::{settings, updates_state};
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
        #[qproperty(bool, pacman_install)]
        #[qproperty(bool, enabled)]
        #[qproperty(QString, version)]
        #[qproperty(QString, ready)]
        #[qproperty(bool, busy)]
        #[qproperty(QString, result)]
        #[qproperty(bool, rollback_failed)]
        type UpdatesView = super::UpdatesViewRust;
    }

    impl cxx_qt::Threading for UpdatesView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut UpdatesView>);
        #[qinvokable]
        fn choose_enabled(self: Pin<&mut UpdatesView>, on: bool);
        #[qinvokable]
        fn check_now(self: Pin<&mut UpdatesView>);
        #[qinvokable]
        fn restart_to_update(self: Pin<&mut UpdatesView>);
        #[qinvokable]
        fn retry_rollback(self: Pin<&mut UpdatesView>);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::UpdatesView>>> = Mutex::new(None);

#[derive(Default)]
pub struct UpdatesViewRust {
    pacman_install: bool,
    enabled: bool,
    version: QString,
    ready: QString,
    busy: bool,
    result: QString,
    rollback_failed: bool,
}

impl qobject::UpdatesView {
    fn attach(mut self: Pin<&mut Self>) {
        let thread = self.as_mut().qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
        self.as_mut().set_pacman_install(updates_state::is_pacman_install());
        self.as_mut().set_version(QString::from(&updates_state::current().to_string()));
        self.as_mut().set_enabled(settings::read(updates_state::switched_on_in));
        self.apply(updates_state::get());
    }

    /// The switch thread follows the write: on starts the checks, off stops them and any
    /// download under way.
    fn choose_enabled(mut self: Pin<&mut Self>, on: bool) {
        if settings::put_bool(settings::UPDATES_ENABLED, on) {
            self.as_mut().set_enabled(on);
        }
    }

    fn check_now(self: Pin<&mut Self>) {
        updates_state::check_now();
    }

    fn restart_to_update(self: Pin<&mut Self>) {
        updates_state::restart_to_update();
    }

    fn retry_rollback(self: Pin<&mut Self>) {
        updates_state::retry_rollback();
    }

    fn apply(mut self: Pin<&mut Self>, snapshot: updates_state::Snapshot) {
        let ready = snapshot.ready.map(|version| version.to_string()).unwrap_or_default();
        self.as_mut().set_ready(QString::from(&ready));
        self.as_mut().set_busy(snapshot.busy);
        self.as_mut().set_result(QString::from(&snapshot.result));
        self.as_mut().set_rollback_failed(snapshot.rollback_failed);
    }
}

pub fn publish() {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    if let Some(thread) = view.as_ref() {
        let _ = thread.queue(|view| view.apply(updates_state::get()));
    }
}
