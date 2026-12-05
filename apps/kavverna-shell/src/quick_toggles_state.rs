use crate::quick_toggles_view;
use crate::switch::Running;
use kde_bridge::desktop_settings::{self, NightLight, NightLightControl};
use kde_bridge::removable::{self, Refusal};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Refresh,
    Dark(bool),
    NightLight(bool),
    Lock,
    ScreensOff,
    Eject,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub dark: bool,
    pub night_light: NightLight,
    /// What the eject button would take out; empty disables it.
    pub removable: Vec<String>,
    pub ejecting: bool,
    /// Why the last eject did not happen, in the words the row shows; empty when it did.
    pub eject_refusal: &'static str,
}

static COMMANDS: Mutex<Option<Sender<Command>>> = Mutex::new(None);
static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);

/// KWin takes a moment to act on a changed night light, so its state is read again after this.
const SETTLE: Duration = Duration::from_millis(700);

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn get() -> Snapshot {
    held(&LAST).clone().unwrap_or_default()
}

pub fn send(command: Command) {
    if let Some(commands) = held(&COMMANDS).as_ref() {
        let _ = commands.send(command);
    }
}

fn record_path() -> PathBuf {
    directories::ProjectDirs::from("dev", "", "kavverna")
        .map(|dirs| {
            dirs.state_dir().unwrap_or(dirs.data_local_dir()).join("night-light-before.ini")
        })
        .unwrap_or_else(|| std::env::temp_dir().join("kavverna-night-light-before.ini"))
}

pub fn start(runtime: &tokio::runtime::Handle) -> Option<Running> {
    let (commands, incoming) = std::sync::mpsc::channel();
    *held(&COMMANDS) = Some(commands);
    let runtime = runtime.clone();
    Running::spawn("kavverna-quick", stop, move || run(&runtime, incoming))
}

/// Dropping the sender ends the loop, and the night light control goes with it: a hold on a
/// schedule ends with its connection, so switching the toggles off lets the schedule run.
fn stop() {
    *held(&COMMANDS) = None;
    *held(&LAST) = None;
    quick_toggles_view::publish();
}

fn publish(snapshot: Snapshot) {
    *held(&LAST) = Some(snapshot);
    quick_toggles_view::publish();
}

fn read(runtime: &tokio::runtime::Handle, night: &NightLightControl) -> Snapshot {
    let removable = match runtime.block_on(removable::mounted()) {
        Ok(found) => found.into_iter().map(|removable| removable.label).collect(),
        Err(err) => {
            tracing::debug!(%err, "removable disks unreadable");
            Vec::new()
        }
    };
    Snapshot {
        dark: desktop_settings::dark(),
        night_light: runtime.block_on(night.read()),
        removable,
        ejecting: false,
        eject_refusal: "",
    }
}

fn run(runtime: &tokio::runtime::Handle, commands: Receiver<Command>) {
    let mut night = NightLightControl::new(desktop_settings::config_root(), record_path());
    publish(read(runtime, &night));
    for command in commands {
        let mut eject_refusal = "";
        match command {
            Command::Refresh => {}
            Command::Dark(on) => {
                if let Err(err) = desktop_settings::set_dark(on) {
                    tracing::warn!(%err, "dark mode not changed");
                }
            }
            Command::NightLight(on) => {
                if let Err(err) = runtime.block_on(night.set(on)) {
                    tracing::warn!(%err, "night light not changed");
                }
                publish(read(runtime, &night));
                std::thread::sleep(SETTLE);
            }
            Command::Lock => {
                if let Err(err) = runtime.block_on(desktop_settings::lock_screen()) {
                    tracing::warn!(%err, "the screen did not lock");
                }
            }
            Command::ScreensOff => {
                if let Err(err) = runtime.block_on(desktop_settings::screens_off()) {
                    tracing::warn!(%err, "the screens stayed on");
                }
            }
            Command::Eject => {
                publish(Snapshot { ejecting: true, ..get() });
                if let Err(err) = runtime.block_on(removable::eject_all()) {
                    tracing::warn!(%err, "a removable disk was not ejected");
                    eject_refusal = words(err.refusal());
                }
            }
        }
        publish(Snapshot { eject_refusal, ..read(runtime, &night) });
    }
}

pub fn words(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::InUse => "In use",
        Refusal::NotAllowed => "Not allowed",
        Refusal::Other => "Could not eject",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_has_its_own_short_words() {
        assert_eq!(words(Refusal::InUse), "In use");
        assert_eq!(words(Refusal::NotAllowed), "Not allowed");
        assert_eq!(words(Refusal::Other), "Could not eject");
    }
}
