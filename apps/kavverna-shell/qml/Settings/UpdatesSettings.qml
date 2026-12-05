import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var updates

    title: "UPDATES"
    detail: "Version " + section.updates.version
    spacing: section.theme.pad

    Label {
        Layout.fillWidth: true
        visible: !section.updates.pacman_install
        text: "Updates come with the package."
        font.pixelSize: section.theme.textBody
        color: section.theme.secondaryText
        wrapMode: Text.WordWrap
    }

    SettingRow {
        theme: section.theme
        visible: section.updates.pacman_install
        title: "Check for updates"
        on: section.updates.enabled
        onToggled: (value) => section.updates.choose_enabled(value)

        ToolTip.visible: hovered.hovered
        ToolTip.delay: 600
        ToolTip.text: "Once a day, from GitHub releases. Off, nothing is sent."

        HoverHandler { id: hovered }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: section.updates.pacman_install
        spacing: section.theme.gapSnug

        Label {
            Layout.fillWidth: true
            text: "Version " + section.updates.version
                  + (section.updates.result.length > 0 ? " · " + section.updates.result : "")
            font.pixelSize: section.theme.textBody
            color: section.theme.secondaryText
            elide: Text.ElideRight
        }

        PillButton {
            theme: section.theme
            visible: section.updates.enabled && section.updates.ready.length === 0
                     && !section.updates.rollback_failed
            enabled: !section.updates.busy
            text: "Check now"
            onClicked: section.updates.check_now()
        }

        PillButton {
            theme: section.theme
            visible: section.updates.rollback_failed
            enabled: !section.updates.busy
            text: "Try again"
            onClicked: section.updates.retry_rollback()
        }

        PillButton {
            theme: section.theme
            visible: section.updates.enabled && section.updates.ready.length > 0
            enabled: !section.updates.busy
            active: true
            text: "Restart to update"
            onClicked: section.updates.restart_to_update()
        }
    }
}
