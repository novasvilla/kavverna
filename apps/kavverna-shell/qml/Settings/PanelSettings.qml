import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var hub

    title: "PANEL"
    detail: "Where it opens, whether it floats over everything"
    spacing: section.theme.pad

    ChoiceRow {
        theme: section.theme
        title: "Where the panel opens"
        detail: "By the icon follows the tray, wherever its bar lives. Where I left it "
                + "keeps the spot the panel was dragged to, one per screen."
        choices: [
            { label: "By the tray icon", value: 0 },
            { label: "Where I left it", value: 1 },
            { label: "Bottom right", value: 2 }
        ]
        current: section.hub.placement
        onPicked: (value) => section.hub.choose_placement(value, Window.width, Window.height)
    }

    SettingRow {
        theme: section.theme
        title: "Stay above every window"
        detail: "On, the panel floats over everything, fullscreen included. Off, it sits with ordinary panels, fullscreen applications cover it, and it closes once another window takes the focus."
        on: section.hub.panel_on_top
        onToggled: (value) => section.hub.choose_panel_on_top(value)
    }

    Label {
        Layout.fillWidth: true
        text: "Drag the panel by its header to move it."
        font.pixelSize: section.theme.textBody
        color: section.theme.secondaryText
        wrapMode: Text.WordWrap
    }
}
