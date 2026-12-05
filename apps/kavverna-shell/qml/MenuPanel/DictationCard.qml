import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "../Shared"

/// Dictation at hand: on or off, the model, the language and when silence ends it. Words and
/// the graphics card are set once and left, so they stay in Settings.
Card {
    id: card

    required property var dictation

    signal settingsWanted()

    // The numbering DictationView gives each phase.
    readonly property int off: 0
    readonly property int listening: 3
    readonly property int thinking: 4

    readonly property var models: JSON.parse(card.dictation.models_json || "[]")
    readonly property var installed: card.models.filter((model) => model.installed)
    readonly property var downloading: card.models.find((model) => model.progress >= 0)
    readonly property var found: card.models.find((model) => model.found >= 0)
    readonly property var recommended: card.models.find((model) => model.recommended)
    readonly property bool hasModel: card.models.some((model) => model.inUse)
    readonly property var languages: ["es", "en", "auto"]

    readonly property string status: card.downloading
        ? "Downloading " + card.downloading.label + ", "
          + Math.floor(card.downloading.progress * 100) + "%"
        : card.found ? "Found on disk"
        : card.dictation.phase === card.off ? "Off"
        : !card.hasModel ? "No model"
        : card.dictation.phase === card.listening ? "Listening"
        : card.dictation.phase === card.thinking ? "Transcribing"
        : "Ready"

    // Recommending a model wakes every graphics driver, so it waits until the card is seen.
    onVisibleChanged: if (card.visible) card.dictation.survey()
    Component.onCompleted: if (card.visible) card.dictation.survey()

    spacing: card.theme.gap

    RowLayout {
        Layout.fillWidth: true
        spacing: card.theme.gap

        Kirigami.Icon {
            source: "audio-input-microphone"
            implicitWidth: card.theme.iconLarge
            implicitHeight: card.theme.iconLarge
            isMask: true
            color: card.dictation.phase !== card.off ? card.theme.accent
                                                     : card.theme.secondaryText
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1

            RowLayout {
                Layout.fillWidth: true
                spacing: card.theme.gapSnug

                Label {
                    text: "Dictation"
                    font.pixelSize: card.theme.textStrong
                    font.bold: true
                    color: card.theme.primaryText
                }

                Label {
                    text: "Meta+H"
                    font.pixelSize: card.theme.textFine
                    color: card.theme.mutedText
                }
            }

            Label {
                Layout.fillWidth: true
                text: card.status
                font.pixelSize: card.theme.textBody
                color: card.dictation.phase !== card.off && card.hasModel
                       ? card.theme.accent : card.theme.secondaryText
                elide: Text.ElideRight
            }
        }

        Toggle {
            theme: card.theme
            text: "Dictation"
            on: card.dictation.phase !== card.off
            onSwitched: (wanted) => card.dictation.choose_enabled(wanted)
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: card.theme.gapSnug

        Label {
            text: "Model"
            font.pixelSize: card.theme.textStrong
            font.bold: true
            color: card.theme.primaryText
        }

        ChoiceList {
            theme: card.theme
            visible: card.installed.length > 0
            choices: card.installed.map((model, at) => ({ label: model.label, value: at }))
            current: card.installed.findIndex((model) => model.inUse)
            onPicked: (value) => card.dictation.use_model(card.installed[value].id)
        }

        RowLayout {
            Layout.fillWidth: true
            visible: card.downloading !== undefined
            spacing: card.theme.gapSnug

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: card.theme.progressHeight
                radius: card.theme.progressHeight / 2
                color: card.theme.sunken

                Rectangle {
                    width: parent.width * (card.downloading ? card.downloading.progress : 0)
                    height: parent.height
                    radius: card.theme.progressHeight / 2
                    color: card.theme.accent
                }
            }

            IconButton {
                theme: card.theme
                source: "dialog-cancel"
                size: card.theme.iconSmall
                text: "Cancel download"
                onClicked: card.dictation.cancel_download()
            }
        }

        PillButton {
            theme: card.theme
            Layout.fillWidth: true
            visible: card.downloading === undefined && card.found === undefined
                     && card.recommended !== undefined
                     && !card.recommended.installed
            text: card.recommended ? "Download " + card.recommended.label + ", "
                                     + card.recommended.size : ""
            onClicked: card.dictation.download(card.recommended.id)
        }

        Label {
            Layout.fillWidth: true
            visible: card.dictation.download_notice.length > 0
            text: card.dictation.download_notice
            font.pixelSize: card.theme.textSmall
            color: card.theme.ember
            wrapMode: Text.WordWrap
        }
    }

    ChoiceRow {
        theme: card.theme
        title: "Language"
        choices: [
            { label: "Español", value: 0 },
            { label: "English", value: 1 },
            { label: "Automatic", value: 2 }
        ]
        current: card.languages.indexOf(card.dictation.language)
        onPicked: (value) => card.dictation.choose_language(card.languages[value])
    }

    ChoiceRow {
        theme: card.theme
        title: "Stop after silence"
        choices: [
            { label: "Off", value: 0 },
            { label: "3 s", value: 3 },
            { label: "5 s", value: 5 },
            { label: "10 s", value: 10 }
        ]
        current: card.dictation.silence
        onPicked: (value) => card.dictation.choose_silence(value)
    }

    Pressable {
        id: more

        theme: card.theme
        text: "All dictation settings"
        padding: card.theme.gapTight
        // The hover fill reaches past the text; the text itself lines up with the card's.
        Layout.leftMargin: -card.theme.gapTight
        fill: more.down ? card.theme.controlDown
            : more.hovered ? card.theme.control : "transparent"
        onClicked: card.settingsWanted()

        contentItem: RowLayout {
            spacing: card.theme.gapSnug

            Label {
                text: more.text
                font.pixelSize: card.theme.textBody
                color: card.theme.accent
            }

            Kirigami.Icon {
                source: "go-next"
                implicitWidth: card.theme.iconSmall
                implicitHeight: card.theme.iconSmall
                isMask: true
                color: card.theme.accent
            }
        }
    }
}
