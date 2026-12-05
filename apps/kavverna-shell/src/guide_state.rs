use kde_bridge::shortcut_list::{self, Group};
use std::sync::OnceLock;

static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();

pub fn serve(runtime: tokio::runtime::Handle) {
    let _ = RUNTIME.set(runtime);
}

/// Asks KGlobalAccel afresh, off the Qt thread; `None` when it could not be reached.
pub fn read(answer: impl FnOnce(Option<Vec<Group>>) + Send + 'static) {
    let Some(runtime) = RUNTIME.get() else {
        answer(None);
        return;
    };
    runtime.spawn(async move {
        match shortcut_list::all().await {
            Ok(groups) => answer(Some(groups)),
            Err(err) => {
                tracing::warn!(%err, "the global shortcuts could not be read");
                answer(None);
            }
        }
    });
}
