import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var hub

    title: "ABOUT"
    detail: "Version, where the settings live, what this machine offers"
    spacing: section.theme.gap

    RowLayout {
        Layout.fillWidth: true
        spacing: section.theme.gap

        Label {
            text: "Kavverna"
            font.pixelSize: section.theme.textStrong
            font.bold: true
            color: section.theme.primaryText
        }

        Label {
            text: section.hub.version
            font.pixelSize: section.theme.textBody
            color: section.theme.mutedText
        }

        Item { Layout.fillWidth: true }
    }

    Label {
        Layout.fillWidth: true
        text: "One tray icon for the utilities a Linux desktop is missing. Everything "
              + "runs on this machine, with no account and nothing sent anywhere."
        font.pixelSize: section.theme.textBody
        color: section.theme.secondaryText
        wrapMode: Text.WordWrap
    }

    Label {
        Layout.fillWidth: true
        text: "Inspired by Vorssaint for macOS. Written from scratch in Rust, not "
              + "ported from it."
        font.pixelSize: section.theme.textBody
        color: section.theme.secondaryText
        wrapMode: Text.WordWrap
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: section.theme.gapSnug

        Repeater {
            model: [
                { label: "Repository", url: "https://github.com/novasvilla/kavverna" },
                { label: "Issues",
                  url: "https://github.com/novasvilla/kavverna/issues" },
                { label: "Author", url: "https://github.com/novasvilla" }
            ]

            delegate: PillButton {
                required property var modelData
                theme: section.theme
                Layout.fillWidth: true
                text: modelData.label
                onClicked: Qt.openUrlExternally(modelData.url)
            }
        }
    }

    Label {
        Layout.fillWidth: true
        text: "GPL-3.0-or-later. Settings at " + section.hub.settings_path
        font.pixelSize: section.theme.textSmall
        color: section.theme.mutedText
        wrapMode: Text.WrapAnywhere
    }
}
