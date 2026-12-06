import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var jiggle
    required property var features
    required property var shows
    required property var switchedOn

    title: "TOOLS"
    detail: "Quick toggles, the shortcut guide, the mouse jiggle"
    spacing: section.theme.pad
    visible: ["quick-toggles", "shortcut-guide", "mouse-jiggle"].some((id) => section.shows(id))

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "quick-toggles"
    }

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "shortcut-guide"
    }

    SettingRow {
        theme: section.theme
        visible: section.shows("mouse-jiggle")
        title: "Mouse jiggle"
        detail: section.jiggle.jiggle_available ? "" : "Needs KWin fake input"
        enabled: section.jiggle.jiggle_available
        on: section.jiggle.mouse_jiggle
        onToggled: (value) => section.jiggle.choose_mouse_jiggle(value)
    }

    ChoiceRow {
        theme: section.theme
        visible: section.jiggle.mouse_jiggle
        title: "Nudge no sooner than"
        current: section.jiggle.jiggle_shortest
        choices: [
            { label: "1m", value: 1 },
            { label: "2m", value: 2 },
            { label: "5m", value: 5 },
            { label: "10m", value: 10 },
            { label: "15m", value: 15 }
        ]
        onPicked: (value) => section.jiggle.choose_jiggle_shortest(value)
    }

    ChoiceRow {
        theme: section.theme
        visible: section.jiggle.mouse_jiggle
        title: "And no later than"
        detail: "The wait is drawn afresh between the two, so it does not look like a timer."
        current: section.jiggle.jiggle_longest
        choices: [
            { label: "2m", value: 2 },
            { label: "5m", value: 5 },
            { label: "10m", value: 10 },
            { label: "15m", value: 15 },
            { label: "30m", value: 30 }
        ]
        onPicked: (value) => section.jiggle.choose_jiggle_longest(value)
    }

    ChoiceRow {
        theme: section.theme
        visible: section.jiggle.mouse_jiggle
        title: "What a nudge does"
        current: section.jiggle.jiggle_activity
        choices: [
            { label: "Pointer", value: 0 },
            { label: "Key", value: 1 },
            { label: "Both", value: 2 }
        ]
        onPicked: (value) => section.jiggle.choose_jiggle_activity(value)
    }

    ChoiceRow {
        theme: section.theme
        title: "Which key"
        detail: "For the watchers that count keys rather than pointer movement."
        visible: section.jiggle.mouse_jiggle && section.jiggle.jiggle_activity !== 0
        current: section.jiggle.jiggle_keystroke
        choices: [
            { label: "Shift", value: 0 },
            { label: "Up and down", value: 1 }
        ]
        onPicked: (value) => section.jiggle.choose_jiggle_keystroke(value)
    }
}
