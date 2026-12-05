use crate::actions::{self, Action};
use crate::settings;
use kde_bridge::shortcuts::ShortcutEvent;

const COMPONENT: &str = "kavverna";
const FRIENDLY: &str = "Kavverna";

pub fn serve(runtime: tokio::runtime::Handle) {
    let shortcuts = settings::read(actions::registered_in);
    let (events, incoming) = std::sync::mpsc::channel();

    runtime.spawn(async move {
        if let Err(err) =
            kde_bridge::shortcuts::serve(COMPONENT, FRIENDLY, &shortcuts, events).await
        {
            tracing::error!(%err, "no global shortcuts");
        }
    });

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
