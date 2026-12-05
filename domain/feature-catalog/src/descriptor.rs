use crate::Feature;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum_macros::EnumIter)]
pub enum Group {
    Sound,
    Monitoring,
    Clipboard,
    Energy,
    Tools,
}

impl Group {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Sound => "Sound",
            Self::Monitoring => "Monitoring",
            Self::Clipboard => "Clipboard",
            Self::Energy => "Energy",
            Self::Tools => "Tools",
        }
    }
}

/// A curated claim about what a feature costs at rest, not a live measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnergyProfile {
    Idle,
    Periodic,
    WatchesClipboard,
    WatchesInput,
}

impl EnergyProfile {
    /// Shown beside the utility in the settings list. Someone deciding what to leave switched on
    /// is asking what it costs them, and the honest answer for most of these is nothing.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Nothing at rest",
            Self::Periodic => "Reads on a timer",
            Self::WatchesClipboard => "Watches the clipboard",
            Self::WatchesInput => "Waits on a key",
        }
    }
}

/// Whether the feature exists yet. The catalogue is what Kavverna is for rather than what it
/// has finished, so something on its way is listed and says so instead of being left out and
/// forgotten about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Built,
    Planned,
}

#[derive(Debug, Clone, Copy)]
pub struct Descriptor {
    pub title: &'static str,
    pub summary: &'static str,
    pub group: Group,
    pub icon: &'static str,
    pub energy: EnergyProfile,
    pub readiness: Readiness,
    pub enable_keys: &'static [&'static str],
    /// What the first enable key reads as while nobody has set it. Changing one switches the
    /// utility on or off for everyone who never touched it.
    pub switched_on_by_default: bool,
}

impl Feature {
    /// Exhaustive by design: adding a variant must fail the build here.
    pub const fn describe(self) -> Descriptor {
        match self {
            Self::VolumeMixer => Descriptor {
                title: "Volume mixer",
                summary: "One row per application, with exact percentages, boost and mute.",
                group: Group::Sound,
                icon: "audio-volume-high",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["volume-mixer.enabled"],
                switched_on_by_default: true,
            },
            Self::OutputSwitcher => Descriptor {
                title: "Output switcher",
                summary: "Step through the outputs you choose, from a shortcut or the tray.",
                group: Group::Sound,
                icon: "audio-headphones",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["output-switcher.enabled"],
                switched_on_by_default: true,
            },
            Self::MicrophoneTools => Descriptor {
                title: "Microphone tools",
                summary: "Pin a preferred input and mute every microphone at once.",
                group: Group::Sound,
                icon: "audio-input-microphone",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["microphone-tools.enabled"],
                switched_on_by_default: true,
            },
            Self::SystemMonitor => Descriptor {
                title: "System monitor",
                summary: "CPU, GPU and memory with two minutes behind each, and temperatures.",
                group: Group::Monitoring,
                icon: "utilities-system-monitor",
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Built,
                enable_keys: &["system-monitor.enabled"],
                switched_on_by_default: true,
            },
            Self::NetworkMonitor => Descriptor {
                title: "Network",
                summary: "Live rates and session totals per interface.",
                group: Group::Monitoring,
                icon: "network-wired",
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Built,
                enable_keys: &["network-monitor.enabled"],
                switched_on_by_default: true,
            },
            Self::AgentUsage => Descriptor {
                title: "AI agents",
                summary: "How much of each coding agent's allowance is used, read from local \
                          files only: no network, no credentials.",
                group: Group::Monitoring,
                icon: "utilities-terminal",
                // A read of a few local files every minute, and only while the panel is open.
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Built,
                enable_keys: &["agent-usage.enabled"],
                switched_on_by_default: true,
            },
            Self::MonitorAlerts => Descriptor {
                title: "Alerts",
                summary: "Notify on sustained load, high temperature, memory pressure or low disk.",
                group: Group::Monitoring,
                icon: "dialog-warning",
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Planned,
                enable_keys: &["monitor-alerts.enabled"],
                switched_on_by_default: false,
            },
            Self::ClipboardHistory => Descriptor {
                title: "Clipboard history",
                summary: "Text, images and files with pinning, search and preview.",
                group: Group::Clipboard,
                icon: "edit-paste",
                energy: EnergyProfile::WatchesClipboard,
                readiness: Readiness::Built,
                enable_keys: &["clipboard-history.enabled"],
                // A history of everything copied is not something to start keeping on somebody's
                // behalf.
                switched_on_by_default: false,
            },
            Self::ClipboardAutoClear => Descriptor {
                title: "Auto clear clipboard",
                summary: "Empty the clipboard on a timer, on lock or on sleep.",
                group: Group::Clipboard,
                icon: "edit-clear-all",
                energy: EnergyProfile::WatchesClipboard,
                readiness: Readiness::Built,
                enable_keys: &["clipboard-auto-clear.enabled"],
                switched_on_by_default: true,
            },
            Self::CleanUrl => Descriptor {
                title: "Clean URL",
                summary: "Strip tracking parameters from copied links.",
                group: Group::Clipboard,
                icon: "link",
                energy: EnergyProfile::WatchesClipboard,
                readiness: Readiness::Built,
                enable_keys: &["clean-url.enabled"],
                // It rewrites what somebody copied, and doing that unasked is rude.
                switched_on_by_default: false,
            },
            Self::ClipboardTransform => Descriptor {
                title: "Transform the clipboard",
                summary: "Make what was copied plain, laid out JSON or Markdown before pasting.",
                group: Group::Clipboard,
                icon: "edit-paste-style",
                // It holds the clipboard connection open so a transform can read and replace
                // what was copied, even with the history switched off.
                energy: EnergyProfile::WatchesClipboard,
                readiness: Readiness::Built,
                enable_keys: &["clipboard-transform.enabled"],
                switched_on_by_default: true,
            },
            Self::KeepAwake => Descriptor {
                title: "Keep awake",
                summary: "Hold off sleep on a timer or indefinitely, letting displays sleep.",
                group: Group::Energy,
                icon: "preferences-system-power-management",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["keep-awake.enabled"],
                switched_on_by_default: true,
            },
            Self::MouseJiggle => Descriptor {
                title: "Mouse jiggle",
                summary: "Nudge the pointer on an interval so idle watchers see activity.",
                group: Group::Tools,
                icon: "input-mouse",
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Built,
                enable_keys: &["mouse-jiggle.enabled"],
                switched_on_by_default: false,
            },
            Self::Dictation => Descriptor {
                title: "Dictation",
                summary: "Speak and have the words pasted where you are typing.",
                group: Group::Tools,
                icon: "audio-input-microphone",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["dictation.enabled"],
                switched_on_by_default: true,
            },
            Self::QuickToggles => Descriptor {
                title: "Quick toggles",
                summary: "Dark mode, night light, lock, screens off and eject in one row.",
                group: Group::Tools,
                icon: "preferences-desktop-theme-global",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["quick-toggles.enabled"],
                switched_on_by_default: true,
            },
            Self::ShortcutGuide => Descriptor {
                title: "Shortcut guide",
                summary: "Every global shortcut on one screen, opened with Meta+K.",
                group: Group::Tools,
                icon: "input-keyboard",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                enable_keys: &["shortcut-guide.enabled"],
                switched_on_by_default: true,
            },
            Self::FanControl => Descriptor {
                title: "Fan control",
                summary: "Manual speeds and temperature curves with live RPM.",
                group: Group::Energy,
                icon: "sensors-fan",
                energy: EnergyProfile::Periodic,
                readiness: Readiness::Planned,
                enable_keys: &["fan-control.enabled"],
                switched_on_by_default: false,
            },
            Self::Shelf => Descriptor {
                title: "Shelf",
                summary: "Hold files, text and links at the screen edge until they move on.",
                // Beside the clipboard: both are places where things wait to be put somewhere.
                group: Group::Clipboard,
                icon: "mail-attachment",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                // The strip is the one thing the shelf does at rest; installed already
                // covers everything else.
                enable_keys: &["shelf.edge-strip"],
                switched_on_by_default: true,
            },
            Self::Themes => Descriptor {
                title: "Themes",
                summary: "Dress the panel in another palette, applied the moment it is picked.",
                group: Group::Tools,
                icon: "preferences-desktop-color",
                energy: EnergyProfile::Idle,
                readiness: Readiness::Built,
                // The selection key itself: with the feature removed the torch palette
                // applies, and the choice waits untouched for its return.
                enable_keys: &["theme"],
                switched_on_by_default: true,
            },
        }
    }
}
