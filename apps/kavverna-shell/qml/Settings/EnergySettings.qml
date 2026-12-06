import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var features
    required property var keepAwake
    required property var shows
    required property var switchedOn

    title: "ENERGY"
    detail: "How long a hold lasts, what it holds"
    spacing: section.theme.pad
    visible: section.shows("keep-awake")

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "keep-awake"
    }

    SettingRow {
        theme: section.theme
        visible: section.switchedOn("keep-awake")
        title: "Let displays sleep"
        detail: "Blocks automatic suspend only, so screens still turn off and a deliberate suspend still works."
        on: section.keepAwake.allow_display_sleep
        onToggled: (value) => section.keepAwake.choose_display_sleep(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.switchedOn("keep-awake")
        title: "Middle click toggles"
        detail: "Middle click the tray icon to switch keep awake on and off. The right button belongs to the menu."
        on: section.keepAwake.middle_click_toggle
        onToggled: (value) => section.keepAwake.choose_middle_click_toggle(value)
    }

    ChoiceRow {
        theme: section.theme
        visible: section.switchedOn("keep-awake")
        title: "Default duration"
        detail: "What the switch and the tray menu start when they are not told how long for."
        current: section.keepAwake.default_minutes
        choices: [
            { label: "∞", value: 0 },
            { label: "15m", value: 15 },
            { label: "30m", value: 30 },
            { label: "1h", value: 60 },
            { label: "2h", value: 120 },
            { label: "4h", value: 240 },
            { label: "8h", value: 480 }
        ]
        onPicked: (value) => section.keepAwake.choose_default_minutes(value)
    }
}
