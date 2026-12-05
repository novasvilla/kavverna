import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var features
    required property var mixer
    required property var shows
    required property var switchedOn

    title: "SOUND"
    detail: "Mixer, preferred microphone, the outputs the shortcut steps through"
    spacing: section.theme.pad
    visible: section.shows("volume-mixer") || section.shows("microphone-tools")
             || section.shows("output-switcher")

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "volume-mixer"
    }

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "microphone-tools"
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: section.theme.gapSnug
        visible: section.switchedOn("microphone-tools")

        Label {
            text: "Come back to this microphone"
            font.pixelSize: section.theme.textStrong
            font.bold: true
            color: section.theme.primaryText
        }

        Label {
            Layout.fillWidth: true
            text: "Made the default again whenever it is plugged back in. Choosing another one while it is here still works."
            font.pixelSize: section.theme.textBody
            color: section.theme.secondaryText
            wrapMode: Text.WordWrap
        }

        Repeater {
            model: section.mixer.input_names.length

            delegate: Tick {
                required property int index

                Layout.fillWidth: true
                theme: section.theme
                text: section.mixer.input_names[index]
                on: index < section.mixer.input_preferred.length
                    && section.mixer.input_preferred[index]
                onSwitched: (wanted) => section.mixer.choose_preferred_input(
                    section.mixer.input_ids[index], wanted)
            }
        }

        Label {
            Layout.fillWidth: true
            visible: section.mixer.input_names.length === 0
            text: "No microphone is connected."
            font.pixelSize: section.theme.textBody
            color: section.theme.mutedText
        }
    }

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "output-switcher"
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: section.theme.gapSnug
        visible: section.switchedOn("output-switcher")

        Label {
            text: "Move between these outputs"
            font.pixelSize: section.theme.textStrong
            font.bold: true
            color: section.theme.primaryText
        }

        Label {
            Layout.fillWidth: true
            text: "What the shortcut and the tray menu step through. Leave them all ticked to reach every one."
            font.pixelSize: section.theme.textBody
            color: section.theme.secondaryText
            wrapMode: Text.WordWrap
        }

        Repeater {
            model: section.mixer.output_names.length

            delegate: Tick {
                required property int index

                Layout.fillWidth: true
                theme: section.theme
                text: section.mixer.output_names[index]
                on: index < section.mixer.output_in_cycle.length
                    && section.mixer.output_in_cycle[index]
                onSwitched: (wanted) => section.mixer.choose_output_in_cycle(
                    section.mixer.output_ids[index], wanted)
            }
        }
    }
}
