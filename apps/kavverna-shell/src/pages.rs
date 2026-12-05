//! The panel's pages, in tab order: a page's number is its place here.

use crate::settings;
use feature_catalog::Feature;
use preferences::Preferences;

pub struct Page {
    pub name: &'static str,
    /// The page is shown while any of these has a place on it.
    pub needs: &'static [Feature],
}

pub const PAGES: [Page; 5] = [
    Page { name: "energy", needs: &[Feature::KeepAwake] },
    Page {
        name: "sound",
        needs: &[Feature::VolumeMixer, Feature::OutputSwitcher, Feature::MicrophoneTools],
    },
    Page {
        name: "monitoring",
        needs: &[Feature::SystemMonitor, Feature::NetworkMonitor, Feature::AgentUsage],
    },
    Page {
        name: "clipboard",
        needs: &[
            Feature::ClipboardHistory,
            Feature::ClipboardAutoClear,
            Feature::CleanUrl,
            Feature::ClipboardTransform,
            Feature::Shelf,
        ],
    },
    Page {
        name: "tools",
        needs: &[Feature::QuickToggles, Feature::MouseJiggle, Feature::Dictation],
    },
];

/// Mirrors `onPage` in main.qml, which decides the same per card. These three keep their place
/// while installed whatever their key holds: the shelf's key is its edge strip, clean URL's
/// notice shows with the cleaning off, and dictation's card carries its own switch.
fn has_a_place_in(prefs: &Preferences, feature: Feature) -> bool {
    match feature {
        Feature::CleanUrl | Feature::Shelf | Feature::Dictation => {
            settings::is_installed_in(prefs, feature)
        }
        _ => settings::switched_on_in(prefs, feature),
    }
}

pub fn shown_in(prefs: &Preferences) -> [bool; 5] {
    PAGES.map(|page| page.needs.iter().any(|feature| has_a_place_in(prefs, *feature)))
}

/// An unknown name opens the first page rather than nothing.
pub fn number(name: &str) -> i32 {
    PAGES.iter().position(|page| page.name == name).unwrap_or(0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_are_todays_tabs_in_order() {
        let names: Vec<_> = PAGES.iter().map(|page| page.name).collect();
        assert_eq!(names, ["energy", "sound", "monitoring", "clipboard", "tools"]);
    }

    #[test]
    fn every_page_name_opens_its_tab() {
        for (at, page) in PAGES.iter().enumerate() {
            assert_eq!(number(page.name), at as i32);
        }
    }

    fn blank() -> Preferences {
        Preferences::load_from("/nonexistent/kavverna-test/settings.json")
    }

    fn set_switch(prefs: &mut Preferences, feature: Feature, on: bool) {
        prefs.set_bool(feature.describe().enable_keys[0], on);
    }

    fn remove(prefs: &mut Preferences, feature: Feature) {
        prefs.set_bool(&feature.availability_key(), false);
    }

    fn shown(prefs: &Preferences, name: &str) -> bool {
        shown_in(prefs)[number(name) as usize]
    }

    #[test]
    fn a_page_shows_while_any_of_its_utilities_is_switched_on() {
        let mut prefs = blank();
        assert_eq!(shown_in(&prefs), [true; 5]);

        set_switch(&mut prefs, Feature::VolumeMixer, false);
        set_switch(&mut prefs, Feature::OutputSwitcher, false);
        assert!(shown(&prefs, "sound"), "the microphone tools alone keep it");

        set_switch(&mut prefs, Feature::MicrophoneTools, false);
        assert!(!shown(&prefs, "sound"));

        set_switch(&mut prefs, Feature::KeepAwake, false);
        assert!(!shown(&prefs, "energy"));

        set_switch(&mut prefs, Feature::SystemMonitor, false);
        set_switch(&mut prefs, Feature::NetworkMonitor, false);
        assert!(shown(&prefs, "monitoring"));
        set_switch(&mut prefs, Feature::AgentUsage, false);
        assert!(!shown(&prefs, "monitoring"));
    }

    #[test]
    fn a_page_with_everything_removed_is_hidden() {
        let mut prefs = blank();
        for page in &PAGES {
            for feature in page.needs {
                remove(&mut prefs, *feature);
            }
        }
        assert_eq!(shown_in(&prefs), [false; 5]);
    }

    #[test]
    fn the_shelf_clean_url_and_dictation_hold_their_page_whatever_their_key_says() {
        let mut prefs = blank();
        for feature in [
            Feature::ClipboardHistory,
            Feature::ClipboardAutoClear,
            Feature::ClipboardTransform,
            Feature::MouseJiggle,
            Feature::QuickToggles,
        ] {
            set_switch(&mut prefs, feature, false);
        }
        set_switch(&mut prefs, Feature::Shelf, false);
        set_switch(&mut prefs, Feature::CleanUrl, false);
        set_switch(&mut prefs, Feature::Dictation, false);
        assert!(shown(&prefs, "clipboard"));
        assert!(shown(&prefs, "tools"), "dictation keeps the tools page");

        remove(&mut prefs, Feature::Shelf);
        assert!(shown(&prefs, "clipboard"), "clean URL alone keeps it");
        remove(&mut prefs, Feature::CleanUrl);
        assert!(!shown(&prefs, "clipboard"));

        remove(&mut prefs, Feature::Dictation);
        assert!(!shown(&prefs, "tools"));
        set_switch(&mut prefs, Feature::MouseJiggle, true);
        assert!(shown(&prefs, "tools"), "the jiggle switched on brings it back");
    }

    #[test]
    fn the_quick_toggles_alone_keep_the_tools_page() {
        let mut prefs = blank();
        remove(&mut prefs, Feature::Dictation);
        assert!(shown(&prefs, "tools"));
        set_switch(&mut prefs, Feature::QuickToggles, false);
        assert!(!shown(&prefs, "tools"));
    }

    #[test]
    fn the_clipboard_history_switch_alone_keeps_the_clipboard_page() {
        let mut prefs = blank();
        for feature in [
            Feature::ClipboardAutoClear,
            Feature::CleanUrl,
            Feature::ClipboardTransform,
            Feature::Shelf,
        ] {
            remove(&mut prefs, feature);
        }
        set_switch(&mut prefs, Feature::ClipboardHistory, true);
        assert!(shown(&prefs, "clipboard"));
        set_switch(&mut prefs, Feature::ClipboardHistory, false);
        assert!(!shown(&prefs, "clipboard"));
    }

    #[test]
    fn an_unknown_page_opens_energy() {
        assert_eq!(number("banana"), 0);
        assert_eq!(number(""), 0);
    }
}
