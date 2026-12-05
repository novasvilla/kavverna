use crate::guide_state;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use kde_bridge::shortcut_list::{self, Group};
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
        #[qproperty(bool, open)]
        #[qproperty(bool, reading)]
        #[qproperty(bool, unreachable)]
        // Columns of groups as JSON: `[[{component, entries: [{action, keys}]}]]`.
        #[qproperty(QString, columns)]
        #[qproperty(i32, matches)]
        type GuideView = super::GuideViewRust;
    }

    impl cxx_qt::Threading for GuideView {}

    unsafe extern "RustQt" {
        #[qinvokable]
        fn attach(self: Pin<&mut GuideView>);
        #[qinvokable]
        fn lay_out(self: Pin<&mut GuideView>, query: &QString, columns: i32);
        #[qinvokable]
        fn close(self: Pin<&mut GuideView>);
    }
}

use core::pin::Pin;

static VIEW: Mutex<Option<cxx_qt::CxxQtThread<qobject::GuideView>>> = Mutex::new(None);

pub struct GuideViewRust {
    open: bool,
    reading: bool,
    unreachable: bool,
    columns: QString,
    matches: i32,
    groups: Vec<Group>,
    query: String,
    column_count: usize,
}

impl Default for GuideViewRust {
    fn default() -> Self {
        Self {
            open: false,
            reading: false,
            unreachable: false,
            columns: QString::from("[]"),
            matches: 0,
            groups: Vec::new(),
            query: String::new(),
            column_count: 3,
        }
    }
}

fn as_json(columns: &[Vec<Group>]) -> String {
    let columns: Vec<serde_json::Value> = columns
        .iter()
        .map(|column| {
            column
                .iter()
                .map(|group| {
                    let entries: Vec<serde_json::Value> = group
                        .entries
                        .iter()
                        .map(|entry| serde_json::json!({ "action": entry.action, "keys": entry.keys }))
                        .collect();
                    serde_json::json!({ "component": group.component, "entries": entries })
                })
                .collect()
        })
        .collect();
    serde_json::Value::Array(columns).to_string()
}

impl qobject::GuideView {
    fn attach(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        if let Ok(mut view) = VIEW.lock() {
            *view = Some(thread);
        }
    }

    fn lay_out(mut self: Pin<&mut Self>, query: &QString, columns: i32) {
        {
            let mut rust = self.as_mut().rust_mut();
            rust.query = query.to_string();
            rust.column_count = usize::try_from(columns).unwrap_or(1).max(1);
        }
        self.refill();
    }

    fn refill(mut self: Pin<&mut Self>) {
        let shown = shortcut_list::filtered(&self.rust().groups, &self.rust().query);
        let matches = shown.iter().map(|group| group.entries.len()).sum::<usize>();
        let columns = shortcut_list::in_columns(&shown, self.rust().column_count);
        self.as_mut().set_columns(QString::from(&as_json(&columns)));
        self.as_mut().set_matches(i32::try_from(matches).unwrap_or(i32::MAX));
    }

    fn close(self: Pin<&mut Self>) {
        self.set_open(false);
    }

    fn show(mut self: Pin<&mut Self>, groups: Option<Vec<Group>>) {
        self.as_mut().set_reading(false);
        self.as_mut().set_unreachable(groups.is_none());
        self.as_mut().rust_mut().groups = groups.unwrap_or_default();
        self.refill();
    }
}

/// One overlay whatever asks: open closes it, closed reads the shortcuts afresh and opens it.
pub fn toggle() {
    let Ok(view) = VIEW.lock() else {
        return;
    };
    let Some(thread) = view.as_ref() else {
        return;
    };
    let answer_to = thread.clone();
    let _ = thread.queue(move |mut view| {
        if *view.open() {
            view.set_open(false);
            return;
        }
        view.as_mut().set_reading(true);
        view.as_mut().set_open(true);
        guide_state::read(move |groups| {
            let _ = answer_to.queue(move |view| view.show(groups));
        });
    });
}
