use crate::actions::{self, Action};
use crate::settings;
use kde_bridge::shortcuts::ShortcutEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const COMPONENT: &str = "kavverna";
const FRIENDLY: &str = "Kavverna";

/// The task holding the shortcuts' bus connection. KGlobalAccel broadcasts every press, so a
/// process stepping aside for a new version has to stop listening, not only stop answering.
static SERVING: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);
static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
/// Set only by a `stand_down` that really stopped a server, so `resume` never serves twice.
static STOOD_DOWN: AtomicBool = AtomicBool::new(false);

pub fn serve(runtime: tokio::runtime::Handle) {
    let shortcuts = settings::read(actions::registered_in);
    let (events, incoming) = std::sync::mpsc::channel();

    let task = RUNTIME.get_or_init(|| runtime).spawn(async move {
        if let Err(err) =
            kde_bridge::shortcuts::serve(COMPONENT, FRIENDLY, &shortcuts, events).await
        {
            tracing::error!(%err, "no global shortcuts");
        }
    });
    if let Ok(mut serving) = SERVING.lock() {
        *serving = Some(task);
    }

    // Ends when the task above drops its sender.
    let spawned = std::thread::Builder::new().name("kavverna-keys".to_owned()).spawn(move || {
        for event in incoming {
            let (ShortcutEvent::Pressed(id) | ShortcutEvent::Released(id)) = &event;
            let Some(action) = Action::from_id(id) else {
                tracing::warn!(action = %id, "a shortcut fired that nothing answers");
                continue;
            };
            match event {
                ShortcutEvent::Pressed(_) => action.press(),
                ShortcutEvent::Released(_) => action.release(),
            }
        }
    });
    if let Err(err) = spawned {
        tracing::error!(%err, "no thread to answer global shortcuts on");
    }
}

/// Stops listening and marks the shortcuts inactive. Must not run on the bus runtime.
pub fn stand_down() {
    let (Some(task), Some(runtime)) =
        (SERVING.lock().ok().and_then(|mut serving| serving.take()), RUNTIME.get())
    else {
        return;
    };
    task.abort();
    STOOD_DOWN.store(true, Ordering::SeqCst);
    let shortcuts = settings::read(actions::registered_in);
    let released =
        runtime.block_on(kde_bridge::shortcuts::set_inactive(COMPONENT, FRIENDLY, &shortcuts));
    if let Err(err) = released {
        tracing::warn!(%err, "the global shortcuts could not be marked inactive");
    }
}

/// Registers again after `stand_down`, which makes the shortcuts active once more. Does nothing
/// otherwise, since a second server would answer every press twice. True when it served.
pub fn resume() -> bool {
    if !STOOD_DOWN.swap(false, Ordering::SeqCst) {
        return false;
    }
    let Some(runtime) = RUNTIME.get() else {
        return false;
    };
    serve(runtime.clone());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resuming_without_standing_down_serves_nothing() {
        assert!(!resume());
        assert!(SERVING.lock().unwrap().is_none());
    }
}
