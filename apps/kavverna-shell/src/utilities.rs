//! The one place that names which utility runs on which switch.

use crate::switch::Switch;
use crate::{agent_usage_state, settings};
use feature_catalog::Feature;
use preferences::Preferences;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wants {
    pub agents: bool,
}

pub fn wants_in(prefs: &Preferences) -> Wants {
    Wants { agents: settings::switched_on_in(prefs, Feature::AgentUsage) }
}

/// Starts what is switched on, then follows every settings write on a thread of its own, so a
/// utility that takes a while to stop holds up nobody but this thread.
pub fn serve() {
    let spawned = std::thread::Builder::new().name("kavverna-switch".to_owned()).spawn(|| {
        let mut agents = Switch::new(|()| agent_usage_state::start());
        let mut seen = settings::generation();
        loop {
            // Read and released before following, since a utility that stops or starts may
            // read the settings itself.
            let wants = settings::read(wants_in);
            agents.follow(wants.agents.then_some(()));
            seen = settings::wait_for_change(seen);
        }
    });
    if let Err(err) = spawned {
        tracing::error!(%err, "no thread to start the utilities on");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    #[test]
    fn agent_usage_follows_its_switch() {
        let mut prefs = blank();
        assert!(wants_in(&prefs).agents);

        prefs.set_bool(Feature::AgentUsage.describe().enable_keys[0], false);
        assert!(!wants_in(&prefs).agents);
    }
}
