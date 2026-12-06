import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: dictationSection

    required property var dictation
    required property var shows

    title: "DICTATION"
    detail: "Speech model, language, silence, sounds, words, graphics card"
    spacing: dictationSection.theme.pad
    onOpenChanged: if (open) dictationSection.dictation.survey()
    visible: dictationSection.shows("dictation")

    readonly property var models: JSON.parse(dictationSection.dictation.models_json || "[]")
    readonly property bool downloading: models.some((model) => model.progress >= 0
                                                             || model.found >= 0)
    readonly property var languages: ["es", "en", "auto"]

    ColumnLayout {
        Layout.fillWidth: true
        spacing: dictationSection.theme.gapSnug

        Label {
            text: "Model"
            font.pixelSize: dictationSection.theme.textStrong
            font.bold: true
            color: dictationSection.theme.primaryText
        }

        Repeater {
            model: dictationSection.models

            delegate: ColumnLayout {
                id: modelRow
                required property var modelData
                readonly property bool downloading: modelData.progress >= 0
                readonly property bool found: modelData.found >= 0

                Layout.fillWidth: true
                spacing: dictationSection.theme.gapTight

                RowLayout {
                    Layout.fillWidth: true
                    spacing: dictationSection.theme.gapSnug

                    // Gives way first, so the badge stays beside it and the buttons keep their size.
                    LongLabel {
                        theme: dictationSection.theme
                        Layout.fillWidth: true
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        text: modelRow.modelData.label
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        font.pixelSize: dictationSection.theme.textBody
                        font.bold: modelRow.modelData.inUse
                        color: dictationSection.theme.primaryText
                    }

                    Label {
                        visible: modelRow.modelData.recommended
                        text: "Recommended"
                        font.pixelSize: dictationSection.theme.textFine
                        font.bold: true
                        color: dictationSection.theme.accent
                        leftPadding: dictationSection.theme.gapTight
                        rightPadding: dictationSection.theme.gapTight
                        topPadding: dictationSection.theme.badgeInset
                        bottomPadding: dictationSection.theme.badgeInset
                        background: Rectangle {
                            radius: dictationSection.theme.radiusSmall
                            color: dictationSection.theme.selected
                        }
                    }

                    Item { Layout.fillWidth: true }

                    Label {
                        text: modelRow.modelData.size
                        font.pixelSize: dictationSection.theme.textSmall
                        color: dictationSection.theme.secondaryText
                    }

                    PillButton {
                        theme: dictationSection.theme
                        compact: true
                        visible: !modelRow.modelData.installed
                        active: modelRow.downloading || modelRow.found
                        enabled: modelRow.downloading || !dictationSection.downloading
                        text: modelRow.downloading
                              ? Math.floor(modelRow.modelData.progress * 100) + "%"
                              : modelRow.found ? "Found on disk"
                              : "Download"
                        onClicked: if (!modelRow.downloading)
                                       dictationSection.dictation.download(modelRow.modelData.id)
                    }

                    IconButton {
                        theme: dictationSection.theme
                        source: "dialog-cancel"
                        size: dictationSection.theme.iconSmall
                        visible: modelRow.downloading
                        text: "Cancel"
                        onClicked: dictationSection.dictation.cancel_download()
                    }

                    PillButton {
                        theme: dictationSection.theme
                        compact: true
                        visible: modelRow.modelData.installed
                        active: modelRow.modelData.inUse
                        text: modelRow.modelData.inUse ? "In use" : "Use"
                        onClicked: if (!modelRow.modelData.inUse)
                                       dictationSection.dictation.use_model(modelRow.modelData.id)
                    }

                    ConfirmButton {
                        theme: dictationSection.theme
                        source: "edit-delete"
                        visible: modelRow.modelData.installed
                        text: "Delete"
                        confirmText: "Delete?"
                        onConfirmed: dictationSection.dictation.delete_model(modelRow.modelData.id)
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: modelRow.downloading || modelRow.found
                    implicitHeight: dictationSection.theme.progressHeight
                    radius: dictationSection.theme.progressHeight / 2
                    color: dictationSection.theme.sunken

                    Rectangle {
                        width: parent.width * Math.max(0, modelRow.found
                                                          ? modelRow.modelData.found
                                                          : modelRow.modelData.progress)
                        height: parent.height
                        radius: dictationSection.theme.progressHeight / 2
                        color: dictationSection.theme.accent
                    }
                }
            }
        }

        Label {
            Layout.fillWidth: true
            visible: dictationSection.dictation.download_notice.length > 0
            text: dictationSection.dictation.download_notice
            font.pixelSize: dictationSection.theme.textSmall
            color: dictationSection.theme.ember
            wrapMode: Text.WordWrap
        }
    }

    ChoiceRow {
        theme: dictationSection.theme
        title: "Language"
        choices: [
            { label: "Español", value: 0 },
            { label: "English", value: 1 },
            { label: "Automatic", value: 2 }
        ]
        current: dictationSection.languages.indexOf(dictationSection.dictation.language)
        onPicked: (value) => dictationSection.dictation.choose_language(dictationSection.languages[value])
    }

    ChoiceRow {
        theme: dictationSection.theme
        title: "Stop after silence"
        choices: [
            { label: "Off", value: 0 },
            { label: "3 s", value: 3 },
            { label: "5 s", value: 5 },
            { label: "10 s", value: 10 }
        ]
        current: dictationSection.dictation.silence
        onPicked: (value) => dictationSection.dictation.choose_silence(value)
    }

    SettingRow {
        theme: dictationSection.theme
        title: "Sounds"
        on: dictationSection.dictation.sounds
        onToggled: (value) => dictationSection.dictation.choose_sounds(value)
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: dictationSection.theme.gapSnug

        Label {
            text: "Words"
            font.pixelSize: dictationSection.theme.textStrong
            font.bold: true
            color: dictationSection.theme.primaryText
        }

        TextField {
            id: dictationWords
            Layout.fillWidth: true
            text: dictationSection.dictation.words
            placeholderText: "Comma separated"
            placeholderTextColor: dictationSection.theme.mutedText
            font.pixelSize: dictationSection.theme.textBody
            color: dictationSection.theme.primaryText
            selectionColor: dictationSection.theme.selected
            selectedTextColor: dictationSection.theme.primaryText
            onEditingFinished: if (text !== dictationSection.dictation.words)
                                   dictationSection.dictation.choose_words(text)
            background: Rectangle {
                radius: dictationSection.theme.radiusSmall
                color: dictationSection.theme.sunken
                border.width: dictationWords.activeFocus ? dictationSection.theme.hairlineWidth : 0
                border.color: dictationSection.theme.accent
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: dictationSection.theme.gapSnug

        RowLayout {
            spacing: dictationSection.theme.gap

            Label {
                text: "Graphics card"
                font.pixelSize: dictationSection.theme.textStrong
                font.bold: true
                color: dictationSection.theme.primaryText
            }

            Label {
                id: cardMissing
                visible: dictationSection.dictation.card_missing
                text: "Not found"
                font.pixelSize: dictationSection.theme.textBody
                color: dictationSection.theme.ember

                HoverHandler { id: cardMissingHover }

                Bubble {
                    theme: dictationSection.theme
                    target: cardMissing
                    text: "Speech runs slowly without one. If this computer has one, restarting may bring it back."
                    shown: cardMissingHover.hovered
                }
            }
        }

        ChoiceList {
            theme: dictationSection.theme
            choices: [{ label: "Automatic", value: -1 }]
                     .concat(JSON.parse(dictationSection.dictation.cards_json || "[]"))
            current: dictationSection.dictation.card
            onPicked: (value) => dictationSection.dictation.choose_card(value)
        }
    }
}
