//! The workers behind the monitoring page's application folds and its ports list.
//!
//! One "Apps using …" fold is open at a time, and only that one is measured, only while the
//! panel shows: walking every process every two seconds is the most expensive thing the monitor
//! does, and nobody is reading the answer when the fold is shut. What the rows say and how they
//! are ordered lives in `system_monitor::application_rows` and `system_monitor::port_rows`.

use crate::switch::Running;
use crate::{panel, process_view};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use system_monitor::application_rows::{
    Feedback, FeedbackKind, Measure, Phase, Ranking, Resource, Row, SHOWN_EXPANDED, Shown,
    feedback_for, key_from, measure, status_text,
};
use system_monitor::port_rows::{PortRow, PortsShown, port_feedback, port_rows};
use system_monitor::{Action, ProcessControl, ProcessSampler};

/// How long what an action did stays on its row. Long enough to read, and to keep an ended
/// application's row in place for the sentence to sit on.
const FEEDBACK_KEPT: Duration = Duration::from_secs(6);

/// What the worker does next, given whether a fold is open and whether the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing to measure: wait for a fold to open.
    Sleep,
    /// The panel hid with a fold open. The fold closes with it, so the next opening starts
    /// from a closed page rather than from a reading minutes old.
    Close,
    Sample,
}

pub fn next_step(fold_open: bool, panel_open: bool) -> Step {
    match (fold_open, panel_open) {
        (false, _) => Step::Sleep,
        (true, false) => Step::Close,
        (true, true) => Step::Sample,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Wanted {
    resource: Option<Resource>,
    /// Empty for the preferred card.
    card: String,
    holding: bool,
}

enum Message {
    Look,
    End { key: String, action: Action },
}

static WANTED: Mutex<Wanted> =
    Mutex::new(Wanted { resource: None, card: String::new(), holding: false });
static SHOWN_NOW: Mutex<Option<Shown>> = Mutex::new(None);
static FEEDBACK: Mutex<Option<HashMap<String, (Feedback, Instant)>>> = Mutex::new(None);
static MESSAGES: Mutex<Option<Sender<Message>>> = Mutex::new(None);

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn send(message: Message) -> bool {
    match held(&MESSAGES).as_ref() {
        Some(sender) => sender.send(message).is_ok(),
        None => false,
    }
}

/// Opens one fold, or closes them all with `None`. `card` names the card for the graphics
/// fold, empty for the discrete one.
pub fn want(resource: Option<Resource>, card: &str) {
    {
        let mut wanted = held(&WANTED);
        if wanted.resource != resource {
            // A pointer that left with the old fold never said so to this one.
            wanted.holding = false;
            if let Some(said) = held(&FEEDBACK).as_mut() {
                said.retain(|_, (feedback, _)| feedback.kind == FeedbackKind::Working);
            }
        }
        wanted.resource = resource;
        wanted.card = card.to_owned();
    }
    send(Message::Look);
}

pub fn hold(holding: bool) {
    held(&WANTED).holding = holding;
}

pub fn wanted_resource() -> Option<Resource> {
    held(&WANTED).resource
}

fn set_feedback(key: &str, feedback: Feedback) {
    held(&FEEDBACK)
        .get_or_insert_with(HashMap::new)
        .insert(key.to_owned(), (feedback, Instant::now()));
}

/// What is shown now, with every action's result still fresh enough to read on its row.
pub fn get() -> Shown {
    let mut shown = held(&SHOWN_NOW).clone().unwrap_or_default();
    let mut feedback = held(&FEEDBACK);
    let feedback = feedback.get_or_insert_with(HashMap::new);
    // Still running stays until another action replaces it, since it is what offers Force end.
    feedback.retain(|_, (said, at)| {
        matches!(said.kind, FeedbackKind::Working | FeedbackKind::StillRunning)
            || at.elapsed() < FEEDBACK_KEPT
    });
    for row in &mut shown.rows {
        row.feedback = feedback.get(&row.key).map(|(said, _)| said.clone());
    }
    shown
}

/// Ends an application, every process of it as it stands when the worker gets to it. Answers
/// false when nothing is running to do it.
pub fn end(key: &str, force: bool) -> bool {
    let action = if force { Action::ForceStop } else { Action::Terminate };
    if !send(Message::End { key: key.to_owned(), action }) {
        return false;
    }
    let text = if force { "Forcing it to end…" } else { "Ending…" };
    set_feedback(key, Feedback { kind: FeedbackKind::Working, text: text.to_owned() });
    true
}

fn publish(shown: Shown, on_change: fn()) {
    *held(&SHOWN_NOW) = Some(shown);
    on_change();
}

struct Worker {
    plain: ProcessSampler,
    cards: Option<ProcessSampler>,
    ranking: Ranking,
    measured_for: Option<(Resource, String)>,
    last: HashMap<String, Row>,
    due: Option<Instant>,
}

impl Worker {
    fn handle(&mut self, message: Message, on_change: fn()) {
        let Message::End { key, action } = message else {
            return;
        };
        let members = key_from(&key).map(|key| self.plain.members_of(&key)).unwrap_or_default();
        std::thread::spawn(move || {
            let report = ProcessControl::for_this_session().act_on_application(&members, action);
            tracing::info!(%key, ?action, outcomes = ?report.outcomes, "acted on an application");
            set_feedback(&key, feedback_for(&report));
            send(Message::Look);
            on_change();
        });
    }

    fn sample(&mut self, wanted: &Wanted, tick: Duration, on_change: fn()) {
        let Some(resource) = wanted.resource else {
            return;
        };
        let target = (resource, wanted.card.clone());
        if self.measured_for.as_ref() != Some(&target) {
            self.ranking = Ranking::default();
            self.last.clear();
            self.measured_for = Some(target);
        }
        let measured = measure(resource, &wanted.card, &mut self.plain, &mut self.cards);
        let fresh: HashSet<String> = held(&FEEDBACK)
            .as_ref()
            .map(|said| {
                said.iter()
                    .filter(|(_, (_, at))| at.elapsed() < FEEDBACK_KEPT)
                    .map(|(key, _)| key.clone())
                    .collect()
            })
            .unwrap_or_default();
        let sample: Vec<(String, Measure)> =
            measured.rows.iter().map(|row| (row.row.key.clone(), row.measure)).collect();
        let order = self.ranking.update(&sample, wanted.holding, &fresh);
        let mut rows_now: HashMap<String, Row> =
            measured.rows.into_iter().map(|row| (row.row.key.clone(), row.row)).collect();
        let rows: Vec<Row> = order
            .iter()
            .take(SHOWN_EXPANDED)
            .filter_map(|key| {
                rows_now.remove(key).or_else(|| {
                    self.last.get(key).map(|before| Row {
                        value: "—".to_owned(),
                        secondary: String::new(),
                        present: false,
                        ..before.clone()
                    })
                })
            })
            .collect();
        self.last = rows.iter().map(|row| (row.key.clone(), row.clone())).collect();
        let phase = match measured.phase {
            Phase::Idle if !rows.is_empty() => Phase::Ready,
            phase => phase,
        };
        publish(
            Shown {
                resource: Some(resource),
                card: wanted.card.clone(),
                phase,
                status_text: status_text(resource, phase),
                summary_text: measured.summary_text,
                rows,
            },
            on_change,
        );
        self.due = Some(Instant::now() + tick);
    }
}

const TICK: Duration = Duration::from_secs(2);

pub fn start() -> Option<Running> {
    let (sender, messages): (Sender<Message>, Receiver<Message>) = std::sync::mpsc::channel();
    *held(&MESSAGES) = Some(sender);
    Running::spawn("kavverna-procs", stop, || run(TICK, messages, process_view::publish))
}

/// Dropping the one sender wakes the worker, idle or between samples, and ends it. An open fold
/// closes with it, so the page does not come back to a fold that measures nothing.
fn stop() {
    *held(&MESSAGES) = None;
    *held(&WANTED) = Wanted::default();
    *held(&SHOWN_NOW) = None;
    *held(&FEEDBACK) = None;
    process_view::publish();
}

/// Samples the open fold every `tick` while the panel shows, and nothing at all otherwise.
fn run(tick: Duration, messages: Receiver<Message>, on_change: fn()) {
    let mut worker = Worker {
        plain: ProcessSampler::without_graphics(),
        cards: None,
        ranking: Ranking::default(),
        measured_for: None,
        last: HashMap::new(),
        due: None,
    };
    tracing::info!("the application folds are ready");

    loop {
        let wanted = held(&WANTED).clone();
        match next_step(wanted.resource.is_some(), panel::is_open()) {
            Step::Sleep => {
                if worker.measured_for.take().is_some() {
                    worker.due = None;
                    publish(Shown::default(), on_change);
                }
                match messages.recv() {
                    Ok(message) => worker.handle(message, on_change),
                    Err(_) => return,
                }
            }
            Step::Close => {
                {
                    let mut wanted = held(&WANTED);
                    wanted.resource = None;
                    wanted.holding = false;
                }
                worker.measured_for = None;
                worker.due = None;
                publish(Shown::default(), on_change);
            }
            Step::Sample => {
                let switched = worker.measured_for.as_ref()
                    != Some(&(wanted.resource.expect("a fold is open"), wanted.card.clone()));
                let now = Instant::now();
                match worker.due {
                    Some(due) if !switched && now < due => match messages.recv_timeout(due - now) {
                        Ok(message) => worker.handle(message, on_change),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                    _ => worker.sample(&wanted, tick, on_change),
                }
            }
        }
    }
}

static PORTS: Mutex<Option<PortsShown>> = Mutex::new(None);

pub fn ports() -> PortsShown {
    held(&PORTS).clone().unwrap_or_default()
}

fn ports_mut<R>(change: impl FnOnce(&mut PortsShown) -> R) -> R {
    change(held(&PORTS).get_or_insert_with(PortsShown::default))
}

/// Reads the sockets again, off the Qt thread: the descriptor walk is what costs.
pub fn refresh_ports(on_change: fn()) {
    if ports_mut(|shown| std::mem::replace(&mut shown.refreshing, true)) {
        return;
    }
    on_change();
    std::thread::spawn(move || {
        let rows = port_rows(&system_monitor::listening_sockets());
        ports_mut(|shown| {
            shown.rows = rows;
            shown.refreshing = false;
            shown.read = true;
        });
        on_change();
    });
}

/// Ends what holds a port: the holding processes only, not the application around them, since
/// a server started from a terminal belongs to the terminal's surface.
pub fn end_port(key: &str, force: bool, on_change: fn()) {
    let Some(row) = ports_mut(|shown| shown.rows.iter().find(|row| row.key == key).cloned()) else {
        return;
    };
    if !row.endable {
        return;
    }
    let action = if force { Action::ForceStop } else { Action::Terminate };
    let text = if force { "Forcing it to end…" } else { "Ending…" };
    ports_mut(|shown| {
        if let Some(listed) = shown.rows.iter_mut().find(|listed| listed.key == key) {
            listed.feedback = Some(Feedback { kind: FeedbackKind::Working, text: text.to_owned() });
        }
    });
    on_change();
    std::thread::spawn(move || {
        let report = ProcessControl::for_this_session().act_on_application(&row.holders, action);
        tracing::info!(port = row.port, ?action, outcomes = ?report.outcomes, "acted on a port");
        let mut rows = port_rows(&system_monitor::listening_sockets());
        let still = rows.iter().any(|now| now.port == row.port && now.transport == row.transport);
        let said = port_feedback(&report, row.port, still);
        let at = ports_mut(|shown| shown.rows.iter().position(|listed| listed.key == row.key));
        match rows.iter_mut().find(|now| now.key == row.key) {
            Some(now) => now.feedback = Some(said),
            None => {
                let at = at.unwrap_or(rows.len()).min(rows.len());
                rows.insert(at, PortRow { open: still, feedback: Some(said), ..row });
            }
        }
        ports_mut(|shown| {
            shown.rows = rows;
            shown.read = true;
        });
        on_change();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_the_folds_off_ends_the_worker_and_closes_the_fold() {
        let running = start().expect("the worker starts");
        assert!(send(Message::Look), "a running worker takes messages");
        held(&WANTED).resource = Some(Resource::Memory);

        drop(running);

        assert!(!send(Message::Look));
        assert_eq!(wanted_resource(), None);
        assert_eq!(get(), Shown::default());
    }

    #[test]
    fn the_worker_samples_only_an_open_fold_on_a_visible_panel() {
        assert_eq!(next_step(false, true), Step::Sleep);
        assert_eq!(next_step(false, false), Step::Sleep);
        assert_eq!(next_step(true, false), Step::Close, "hiding the panel closes the fold");
        assert_eq!(next_step(true, true), Step::Sample);
    }
}
