//! What a global shortcut or a tray item can ask for, and whether it can be asked right now.

use crate::dictation_state::{self, Command};
use crate::{awake_state, guide_view, mixer_state, panel, settings, shelf_view, updates_state};
use feature_catalog::Feature;
use kde_bridge::shortcuts::{ALT, CONTROL, META, Shortcut};
use preferences::Preferences;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ShowPanel,
    ShowClipboard,
    ToggleAwake,
    MuteEveryInput,
    NextOutput,
    ShowShelf,
    Dictate,
    ShowShortcutGuide,
}

pub const ACTIONS: [Action; 8] = [
    Action::ShowPanel,
    Action::ShowClipboard,
    Action::ToggleAwake,
    Action::MuteEveryInput,
    Action::NextOutput,
    Action::ShowShelf,
    Action::Dictate,
    Action::ShowShortcutGuide,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Removed,
    SwitchedOff,
    Ready,
}

impl Action {
    /// KGlobalAccel stores a binding somebody chose under this id, so renaming one loses it.
    pub const fn id(self) -> &'static str {
        match self {
            Self::ShowPanel => "show-panel",
            Self::ShowClipboard => "show-clipboard",
            Self::ToggleAwake => "toggle-awake",
            Self::MuteEveryInput => "mute-every-input",
            Self::NextOutput => "next-output",
            Self::ShowShelf => "show-shelf",
            Self::Dictate => "dictate",
            Self::ShowShortcutGuide => "shortcut-guide",
        }
    }

    pub const fn owner(self) -> Option<Feature> {
        match self {
            Self::ShowPanel => None,
            Self::ShowClipboard => Some(Feature::ClipboardHistory),
            Self::ToggleAwake => Some(Feature::KeepAwake),
            Self::MuteEveryInput => Some(Feature::MicrophoneTools),
            Self::NextOutput => Some(Feature::OutputSwitcher),
            Self::ShowShelf => Some(Feature::Shelf),
            Self::Dictate => Some(Feature::Dictation),
            Self::ShowShortcutGuide => Some(Feature::ShortcutGuide),
        }
    }

    pub const fn friendly(self) -> &'static str {
        match self {
            Self::ShowPanel => "Show Kavverna",
            Self::ShowClipboard => "Show clipboard history",
            Self::ToggleAwake => "Keep awake",
            Self::MuteEveryInput => "Mute every microphone",
            Self::NextOutput => "Next sound output",
            Self::ShowShelf => "Show the shelf",
            Self::Dictate => "Dictate",
            Self::ShowShortcutGuide => "Show every global shortcut",
        }
    }

    /// Ctrl+Alt and a letter for all but dictation and the guide, rather than the reference app's
    /// four-key combinations: it is the shape a Linux user already reaches for, and Plasma leaves
    /// that row free. Only a default, so a key somebody rebinds in System Settings is kept.
    pub const fn default_keys(self) -> i32 {
        match self {
            Self::ShowPanel => CONTROL | ALT | b'K' as i32,
            Self::ShowClipboard => CONTROL | ALT | b'V' as i32,
            Self::ToggleAwake => CONTROL | ALT | b'A' as i32,
            Self::MuteEveryInput => CONTROL | ALT | b'M' as i32,
            Self::NextOutput => CONTROL | ALT | b'O' as i32,
            // Fires even mid-drag: KWin's drag filter eats only Escape, so this is the way to
            // summon the shelf with a file already in hand.
            Self::ShowShelf => CONTROL | ALT | b'S' as i32,
            // A Meta chord never reaches a terminal as Escape, so it cannot interrupt a coding
            // agent there when Kavverna is closed.
            Self::Dictate => META | b'H' as i32,
            // Free in a stock Plasma, where the Meta row is otherwise mostly taken.
            Self::ShowShortcutGuide => META | b'K' as i32,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        ACTIONS.into_iter().find(|action| action.id() == id)
    }

    pub fn availability_in(self, prefs: &Preferences) -> Availability {
        let Some(owner) = self.owner() else {
            return Availability::Ready;
        };
        if !settings::is_installed_in(prefs, owner) {
            Availability::Removed
        } else if self == Self::ShowShelf || settings::switched_on_in(prefs, owner) {
            // The shelf's key is its edge strip; the shelf itself is there whenever installed.
            Availability::Ready
        } else {
            Availability::SwitchedOff
        }
    }

    pub fn is_ready(self) -> bool {
        settings::read(|prefs| self.availability_in(prefs)) == Availability::Ready
    }

    const fn acts_on_release(self) -> bool {
        matches!(self, Self::Dictate)
    }

    pub fn press(self) {
        if !self.is_ready() {
            tracing::info!(action = self.id(), "pressed while switched off, nothing done");
            return;
        }
        tracing::info!(action = self.id(), "pressed");
        match self {
            Self::ShowPanel => panel::toggle(),
            Self::ShowClipboard => panel::open_page("clipboard"),
            Self::ToggleAwake => awake_state::toggle(),
            Self::MuteEveryInput => {
                mixer_state::mute_every_input(!mixer_state::every_input_muted())
            }
            Self::NextOutput => {
                mixer_state::cycle_output();
            }
            Self::ShowShelf => shelf_view::toggle(),
            // A dictation begun while an update installs would be cut short when it starts.
            Self::Dictate if updates_state::applying() => {
                tracing::info!("dictation held back while an update applies");
            }
            Self::Dictate => {
                dictation_state::send(Command::KeyPressed);
            }
            Self::ShowShortcutGuide => guide_view::toggle(),
        }
    }

    /// Never gated: a release lost after its press was delivered leaves dictation held down, and
    /// a release with no press before it does nothing.
    pub fn release(self) {
        if self.acts_on_release() {
            dictation_state::send(Command::KeyReleased);
        }
    }
}

/// A removed utility registers nothing, so System Settings never lists a key for something that
/// is not there. A switched-off one keeps its key, which stays bound for when it comes back.
pub fn registered_in(prefs: &Preferences) -> Vec<Shortcut> {
    ACTIONS
        .into_iter()
        .filter(|action| action.availability_in(prefs) != Availability::Removed)
        .map(|action| Shortcut {
            action: action.id(),
            friendly: action.friendly(),
            keys: action.default_keys(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use strum::IntoEnumIterator;

    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    fn remove(prefs: &mut Preferences, feature: Feature) {
        prefs.set_bool(&feature.availability_key(), false);
    }

    fn switch(prefs: &mut Preferences, feature: Feature, on: bool) {
        prefs.set_bool(feature.describe().enable_keys[0], on);
    }

    fn registered_ids(prefs: &Preferences) -> Vec<&'static str> {
        registered_in(prefs).iter().map(|shortcut| shortcut.action).collect()
    }

    #[test]
    fn every_action_reads_back_from_its_id() {
        for action in ACTIONS {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
        assert_eq!(Action::from_id("show-shortcut-guide"), None);
    }

    #[test]
    fn the_shortcut_ids_are_the_released_ones() {
        let ids: Vec<_> = ACTIONS.iter().map(|action| action.id()).collect();
        assert_eq!(
            ids,
            [
                "show-panel",
                "show-clipboard",
                "toggle-awake",
                "mute-every-input",
                "next-output",
                "show-shelf",
                "dictate",
                "shortcut-guide",
            ]
        );
    }

    #[test]
    fn no_two_actions_ask_for_the_same_key() {
        for (index, left) in ACTIONS.iter().enumerate() {
            for right in &ACTIONS[index + 1..] {
                assert_ne!(
                    left.default_keys(),
                    right.default_keys(),
                    "{left:?} and {right:?} want the same key"
                );
            }
        }
    }

    #[test]
    fn a_removed_utility_registers_no_shortcut() {
        let mut prefs = blank();
        assert!(registered_ids(&prefs).contains(&"mute-every-input"));

        remove(&mut prefs, Feature::MicrophoneTools);
        assert_eq!(Action::MuteEveryInput.availability_in(&prefs), Availability::Removed);
        assert!(!registered_ids(&prefs).contains(&"mute-every-input"));
        assert!(registered_ids(&prefs).contains(&"next-output"));
    }

    #[test]
    fn a_switched_off_utility_keeps_its_shortcut_but_is_not_ready() {
        let mut prefs = blank();
        assert_eq!(Action::ToggleAwake.availability_in(&prefs), Availability::Ready);

        switch(&mut prefs, Feature::KeepAwake, false);
        assert_eq!(Action::ToggleAwake.availability_in(&prefs), Availability::SwitchedOff);
        assert!(registered_ids(&prefs).contains(&"toggle-awake"));
    }

    #[test]
    fn showing_the_panel_belongs_to_nobody_and_is_always_ready() {
        let mut prefs = blank();
        for feature in Feature::iter() {
            remove(&mut prefs, feature);
        }
        assert_eq!(Action::ShowPanel.owner(), None);
        assert_eq!(Action::ShowPanel.availability_in(&prefs), Availability::Ready);
        assert_eq!(registered_ids(&prefs), ["show-panel"]);
    }

    #[test]
    fn the_shelf_is_ready_with_its_edge_strip_off() {
        let mut prefs = blank();
        switch(&mut prefs, Feature::Shelf, false);
        assert_eq!(Action::ShowShelf.availability_in(&prefs), Availability::Ready);

        remove(&mut prefs, Feature::Shelf);
        assert_eq!(Action::ShowShelf.availability_in(&prefs), Availability::Removed);
    }

    #[test]
    fn only_dictation_acts_on_release() {
        let acting: Vec<_> =
            ACTIONS.into_iter().filter(|action| action.acts_on_release()).collect();
        assert_eq!(acting, [Action::Dictate]);
    }
}
