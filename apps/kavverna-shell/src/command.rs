use keep_awake::{Hold, Scope};
use std::sync::Mutex;
use std::sync::mpsc::Sender;

pub enum Command {
    Engage(Hold, Scope),
    Extend(std::time::Duration),
    Release,
    NudgeNow,
}

static COMMANDS: Mutex<Option<Sender<Command>>> = Mutex::new(None);

/// `None` stops the awake loop, which ends when its one sender goes.
pub fn publish(sender: Option<Sender<Command>>) {
    *COMMANDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = sender;
}

/// Silently does nothing while neither keep awake nor mouse jiggle is switched on.
pub fn send(command: Command) {
    if let Some(sender) = COMMANDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref()
    {
        let _ = sender.send(command);
    }
}
