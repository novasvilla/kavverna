import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page

    required property var theme
    required property var hub
    required property var keepAwake
    required property var jiggle
    required property var themeChoice
    required property var clipboard
    required property var features
    required property var mixer
    required property var shelf
    required property var dictation
    required property var updates
    /// A row for a utility that was removed would offer settings for something not
    /// running, so each one answers for the utility that owns it.
    required property var shows
    required property var switchedOn
    /// One group open at a time, so the page is an index that unfolds in place rather than a
    /// column somebody has to scroll past to reach the last setting.
    property string openSection: ""

    Layout.fillWidth: true
    spacing: page.theme.pad

    Label {
        Layout.fillWidth: true
        visible: !page.features.settings_writable
        text: "The settings file could not be read. Changes cannot be saved; repair it and restart Kavverna."
        font.pixelSize: page.theme.textBody
        color: page.theme.ember
        wrapMode: Text.WordWrap
    }

    PanelSettings {
        theme: page.theme
        hub: page.hub
        open: page.openSection === "PANEL"
        onToggled: page.openSection = open ? "" : "PANEL"
    }

    AppearanceSettings {
        theme: page.theme
        themeChoice: page.themeChoice
        shows: page.shows
        open: page.openSection === "APPEARANCE"
        onToggled: page.openSection = open ? "" : "APPEARANCE"
    }

    FeaturesCard {
        theme: page.theme
        features: page.features
        open: page.openSection === "UTILITIES"
        onToggled: page.openSection = open ? "" : "UTILITIES"
    }

    SoundSettings {
        theme: page.theme
        features: page.features
        mixer: page.mixer
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "SOUND"
        onToggled: page.openSection = open ? "" : "SOUND"
    }

    DictationSettings {
        theme: page.theme
        dictation: page.dictation
        shows: page.shows
        open: page.openSection === "DICTATION"
        onToggled: page.openSection = open ? "" : "DICTATION"
    }

    ClipboardSettings {
        theme: page.theme
        features: page.features
        clipboard: page.clipboard
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "CLIPBOARD"
        onToggled: page.openSection = open ? "" : "CLIPBOARD"
    }

    ShelfSettings {
        theme: page.theme
        shelf: page.shelf
        shows: page.shows
        open: page.openSection === "SHELF"
        onToggled: page.openSection = open ? "" : "SHELF"
    }

    MonitoringSettings {
        theme: page.theme
        features: page.features
        hub: page.hub
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "MONITORING PAGE"
        onToggled: page.openSection = open ? "" : "MONITORING PAGE"
    }

    EnergySettings {
        theme: page.theme
        features: page.features
        keepAwake: page.keepAwake
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "ENERGY"
        onToggled: page.openSection = open ? "" : "ENERGY"
    }

    ToolsSettings {
        theme: page.theme
        jiggle: page.jiggle
        features: page.features
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "TOOLS"
        onToggled: page.openSection = open ? "" : "TOOLS"
    }

    StartupSettings {
        theme: page.theme
        hub: page.hub
        keepAwake: page.keepAwake
        open: page.openSection === "STARTUP"
        onToggled: page.openSection = open ? "" : "STARTUP"
    }

    UpdatesSettings {
        theme: page.theme
        updates: page.updates
        open: page.openSection === "UPDATES"
        onToggled: page.openSection = open ? "" : "UPDATES"
    }

    AboutSettings {
        theme: page.theme
        hub: page.hub
        open: page.openSection === "ABOUT"
        onToggled: page.openSection = open ? "" : "ABOUT"
    }
}
