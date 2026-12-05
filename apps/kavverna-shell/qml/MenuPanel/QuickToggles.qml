import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

ColumnLayout {
    id: quick

    required property var theme
    required property var hub
    required property var toggles

    Layout.fillWidth: true
    spacing: quick.theme.pad

    SectionLabel {
        theme: quick.theme
        text: "QUICK TOGGLES"
    }

    Card {
        theme: quick.theme
        spacing: quick.theme.gap

        RowLayout {
            Layout.fillWidth: true
            spacing: quick.theme.gapTight

            IconButton {
                theme: quick.theme
                tall: true
                Layout.alignment: Qt.AlignHCenter
                Layout.fillWidth: true
                source: "contrast"
                text: "Dark mode"
                selected: quick.toggles.dark
                onClicked: quick.toggles.choose_dark(!quick.toggles.dark)
            }

            IconButton {
                theme: quick.theme
                tall: true
                Layout.alignment: Qt.AlignHCenter
                Layout.fillWidth: true
                source: "redshift-status-on"
                text: "Night light"
                enabled: quick.toggles.night_light_available
                selected: quick.toggles.night_light
                onClicked: quick.toggles.choose_night_light(!quick.toggles.night_light)
            }

            IconButton {
                theme: quick.theme
                tall: true
                Layout.alignment: Qt.AlignHCenter
                Layout.fillWidth: true
                source: "system-lock-screen"
                text: "Lock"
                onClicked: {
                    quick.hub.dismiss()
                    quick.toggles.lock_screen()
                }
            }

            IconButton {
                theme: quick.theme
                tall: true
                Layout.alignment: Qt.AlignHCenter
                Layout.fillWidth: true
                source: "monitor"
                text: "Screens off"
                onClicked: {
                    quick.hub.dismiss()
                    quick.toggles.screens_off()
                }
            }

            // Disabled rather than hidden, so the row does not jump when a disk comes and goes.
            IconButton {
                theme: quick.theme
                tall: true
                Layout.alignment: Qt.AlignHCenter
                Layout.fillWidth: true
                source: "media-eject"
                text: quick.toggles.removable.length > 0 ? "Eject " + quick.toggles.removable
                                                         : "Eject"
                enabled: quick.toggles.removable.length > 0 && !quick.toggles.ejecting
                onClicked: quick.toggles.eject()
            }
        }

        Label {
            Layout.fillWidth: true
            visible: quick.toggles.eject_failed
            text: "Still in use, not ejected"
            font.pixelSize: quick.theme.textBody
            color: quick.theme.secondaryText
            elide: Text.ElideRight
        }
    }
}
