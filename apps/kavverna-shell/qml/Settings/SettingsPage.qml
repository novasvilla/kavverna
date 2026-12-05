import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

ColumnLayout {
    id: page

    required property var theme
    required property var hub
    required property var clipboard
    required property var features
    required property var mixer
    required property var shelf
    required property var dictation
    /// A row for a utility that was removed would offer settings for something not
    /// running, so each one answers for the utility that owns it.
    required property var shows
    required property var switchedOn
    /// One group open at a time, so the page is an index that unfolds in place rather than a
    /// column somebody has to scroll past to reach the last setting.
    property string openSection: ""
    property bool cleanRulesOpen: false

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
        hub: page.hub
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

    Section {
        id: dictationSection
        theme: page.theme
        title: "DICTATION"
        detail: "Speech model, language, silence, words, graphics card"
        spacing: page.theme.pad
        open: page.openSection === "DICTATION"
        onToggled: page.openSection = open ? "" : "DICTATION"
        onOpenChanged: if (open) page.dictation.survey()
        visible: page.shows("dictation")

        readonly property var models: JSON.parse(page.dictation.models_json || "[]")
        readonly property bool downloading: models.some((model) => model.progress >= 0)
        readonly property var languages: ["es", "en", "auto"]

        ColumnLayout {
            Layout.fillWidth: true
            spacing: page.theme.gapSnug

            Label {
                text: "Model"
                font.pixelSize: page.theme.textStrong
                font.bold: true
                color: page.theme.primaryText
            }

            Repeater {
                model: dictationSection.models

                delegate: ColumnLayout {
                    id: modelRow
                    required property var modelData
                    readonly property bool downloading: modelData.progress >= 0

                    Layout.fillWidth: true
                    spacing: page.theme.gapTight

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: page.theme.gapSnug

                        Label {
                            text: modelRow.modelData.label
                            font.pixelSize: page.theme.textBody
                            font.bold: modelRow.modelData.inUse
                            color: page.theme.primaryText
                        }

                        Label {
                            visible: modelRow.modelData.recommended
                            text: "Recommended"
                            font.pixelSize: page.theme.textFine
                            font.bold: true
                            color: page.theme.accent
                            leftPadding: page.theme.gapTight
                            rightPadding: page.theme.gapTight
                            topPadding: page.theme.badgeInset
                            bottomPadding: page.theme.badgeInset
                            background: Rectangle {
                                radius: page.theme.radiusSmall
                                color: page.theme.selected
                            }
                        }

                        Item { Layout.fillWidth: true }

                        Label {
                            text: modelRow.modelData.size
                            font.pixelSize: page.theme.textSmall
                            color: page.theme.secondaryText
                        }

                        PillButton {
                            theme: page.theme
                            compact: true
                            visible: !modelRow.modelData.installed
                            active: modelRow.downloading
                            enabled: modelRow.downloading || !dictationSection.downloading
                            text: modelRow.downloading
                                  ? Math.floor(modelRow.modelData.progress * 100) + "%"
                                  : "Download"
                            onClicked: if (!modelRow.downloading)
                                           page.dictation.download(modelRow.modelData.id)
                        }

                        IconButton {
                            theme: page.theme
                            source: "dialog-cancel"
                            size: page.theme.iconSmall
                            visible: modelRow.downloading
                            text: "Cancel"
                            onClicked: page.dictation.cancel_download()
                        }

                        PillButton {
                            theme: page.theme
                            compact: true
                            visible: modelRow.modelData.installed
                            active: modelRow.modelData.inUse
                            text: modelRow.modelData.inUse ? "In use" : "Use"
                            onClicked: if (!modelRow.modelData.inUse)
                                           page.dictation.use_model(modelRow.modelData.id)
                        }

                        ConfirmButton {
                            theme: page.theme
                            source: "edit-delete"
                            visible: modelRow.modelData.installed
                            text: "Delete"
                            confirmText: "Delete?"
                            onConfirmed: page.dictation.delete_model(modelRow.modelData.id)
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        visible: modelRow.downloading
                        implicitHeight: page.theme.progressHeight
                        radius: page.theme.progressHeight / 2
                        color: page.theme.sunken

                        Rectangle {
                            width: parent.width * Math.max(0, modelRow.modelData.progress)
                            height: parent.height
                            radius: page.theme.progressHeight / 2
                            color: page.theme.accent
                        }
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                visible: page.dictation.download_notice.length > 0
                text: page.dictation.download_notice
                font.pixelSize: page.theme.textSmall
                color: page.theme.ember
                wrapMode: Text.WordWrap
            }
        }

        ChoiceRow {
            theme: page.theme
            title: "Language"
            choices: [
                { label: "Español", value: 0 },
                { label: "English", value: 1 },
                { label: "Automatic", value: 2 }
            ]
            current: dictationSection.languages.indexOf(page.dictation.language)
            onPicked: (value) => page.dictation.choose_language(dictationSection.languages[value])
        }

        ChoiceRow {
            theme: page.theme
            title: "Stop after silence"
            choices: [
                { label: "Off", value: 0 },
                { label: "3 s", value: 3 },
                { label: "5 s", value: 5 },
                { label: "10 s", value: 10 }
            ]
            current: page.dictation.silence
            onPicked: (value) => page.dictation.choose_silence(value)
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: page.theme.gapSnug

            Label {
                text: "Words"
                font.pixelSize: page.theme.textStrong
                font.bold: true
                color: page.theme.primaryText
            }

            TextField {
                id: dictationWords
                Layout.fillWidth: true
                text: page.dictation.words
                placeholderText: "Comma separated"
                placeholderTextColor: page.theme.mutedText
                font.pixelSize: page.theme.textBody
                color: page.theme.primaryText
                selectionColor: page.theme.selected
                selectedTextColor: page.theme.primaryText
                onEditingFinished: if (text !== page.dictation.words)
                                       page.dictation.choose_words(text)
                background: Rectangle {
                    radius: page.theme.radiusSmall
                    color: page.theme.sunken
                    border.width: dictationWords.activeFocus ? page.theme.hairlineWidth : 0
                    border.color: page.theme.accent
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: page.theme.gapSnug

            Label {
                text: "Graphics card"
                font.pixelSize: page.theme.textStrong
                font.bold: true
                color: page.theme.primaryText
            }

            ChoiceList {
                theme: page.theme
                choices: [{ label: "Automatic", value: -1 }]
                         .concat(JSON.parse(page.dictation.cards_json || "[]"))
                current: page.dictation.card
                onPicked: (value) => page.dictation.choose_card(value)
            }
        }
    }

    Section {
        theme: page.theme
        title: "CLIPBOARD"
        detail: "History, what is skipped, emptying, URL rules, transform"
        spacing: page.theme.pad
        open: page.openSection === "CLIPBOARD"
        onToggled: page.openSection = open ? "" : "CLIPBOARD"
        visible: page.shows("clipboard-history") || page.shows("clipboard-auto-clear")
                 || page.shows("clean-url") || page.shows("clipboard-transform")

        SettingRow {
            theme: page.theme
            visible: page.shows("clipboard-history")
            title: "Save clipboard history"
            detail: "Everything stays on this machine and can be cleared at any time."
            on: page.clipboard.enabled
            onToggled: (value) => page.clipboard.enable(value)
        }

        SettingRow {
            theme: page.theme
            visible: page.shows("clipboard-history") && page.clipboard.enabled
            title: "Also save copied images and files"
            detail: "Images join the history, and files are remembered by where they are."
            on: page.clipboard.images_and_files
            onToggled: (value) => page.clipboard.choose_images_and_files(value)
        }

        SettingRow {
            theme: page.theme
            visible: page.shows("clipboard-history") && page.clipboard.enabled
            title: "Skip text that looks sensitive"
            detail: "Leaves out short strings with no spaces that read like passwords, tokens or keys. Anything an application marks as a secret is never read at all."
            on: page.clipboard.skip_sensitive
            onToggled: (value) => page.clipboard.choose_skip_sensitive(value)
        }

        ChoiceRow {
            theme: page.theme
            visible: page.shows("clipboard-history") && page.clipboard.enabled
            title: "Keep at most"
            detail: "Entries, newest first. Pinned entries do not count toward this."
            current: page.clipboard.limit
            choices: [
                { label: "20", value: 20 },
                { label: "50", value: 50 },
                { label: "100", value: 100 },
                { label: "500", value: 500 },
                { label: "\u221e", value: 0 }
            ]
            onPicked: (value) => page.clipboard.choose_limit(value)
        }

        // The ages come from the view, which refuses any other: a stray number here would
        // delete history.
        ChoiceRow {
            theme: page.theme
            visible: page.shows("clipboard-history") && page.clipboard.enabled
            title: "Keep entries for"
            detail: "Older entries are deleted. Pinned entries are kept however old they are."
            current: page.clipboard.keep_days
            choices: page.clipboard.keep_days_choices.map((days) => ({
                label: days === 0 ? "Forever" : days === 1 ? "1 day" : days + " days",
                value: days
            }))
            onPicked: (value) => page.clipboard.choose_keep_days(value)
        }

        SettingRow {
            theme: page.theme
            visible: page.shows("clean-url")
            title: "Take the tracking out of copied links"
            detail: "Removes campaign and click parameters the moment a link reaches the clipboard, and leaves everything else exactly as it was. Never touches a copy that carries formatting or files."
            on: page.clipboard.clean_links
            onToggled: (value) => page.clipboard.choose_clean_links(value)
        }

        PillButton {
            theme: page.theme
            Layout.fillWidth: true
            visible: page.shows("clean-url")
            text: page.cleanRulesOpen ? "Hide URL rules" : "Edit URL rules…"
            onClicked: page.cleanRulesOpen = !page.cleanRulesOpen
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: page.shows("clean-url") && page.cleanRulesOpen
            spacing: page.theme.gapSnug

            /// Seventy-odd built-in rules are a wall rather than a list, so the ones nobody
            /// has touched stay out of the way: what is shown is what was switched off, what
            /// was added by hand, and whatever the search finds.
            readonly property var shown: {
                const found = []
                const wanted = ruleSearch.text.trim().toLowerCase()
                for (let at = 0; at < page.clipboard.clean_rule_parameters.length; at += 1) {
                    const name = page.clipboard.clean_rule_parameters[at].toLowerCase()
                    const site = page.clipboard.clean_rule_scopes[at].toLowerCase()
                    const off = !page.clipboard.clean_rule_enabled[at]
                    const mine = page.clipboard.clean_rule_custom[at]
                    if (wanted.length > 0 ? (name.indexOf(wanted) >= 0 || site.indexOf(wanted) >= 0)
                                          : (off || mine)) {
                        found.push(at)
                    }
                }
                return found
            }

            TextField {
                id: ruleSearch
                Layout.fillWidth: true
                placeholderText: "Search " + page.clipboard.clean_rule_parameters.length
                                 + " rules by name or site"
                placeholderTextColor: page.theme.mutedText
                font.pixelSize: page.theme.textBody
                color: page.theme.primaryText
                selectionColor: page.theme.selected
                selectedTextColor: page.theme.primaryText
                background: Rectangle {
                    radius: page.theme.radiusSmall
                    color: page.theme.sunken
                    border.width: ruleSearch.activeFocus ? 1 : 0
                    border.color: page.theme.accent
                }
            }

            Label {
                Layout.fillWidth: true
                text: ruleSearch.text.trim().length > 0
                      ? parent.shown.length + " found"
                      : (parent.shown.length === 0
                         ? "Every rule is on. Search to find one and switch it off."
                         : "Switched off or added by you. Search to reach the rest.")
                font.pixelSize: page.theme.textSmall
                color: page.theme.secondaryText
                wrapMode: Text.WordWrap
            }

            Repeater {
                model: parent.shown

                delegate: RowLayout {
                    id: ruleRow
                    required property int modelData
                    readonly property bool yours:
                        modelData < page.clipboard.clean_rule_custom.length
                        && page.clipboard.clean_rule_custom[modelData]

                    Layout.fillWidth: true
                    spacing: page.theme.gapSnug

                    Tick {
                        Layout.fillWidth: true
                        theme: page.theme
                        text: page.clipboard.clean_rule_scopes[ruleRow.modelData] + " · "
                              + page.clipboard.clean_rule_parameters[ruleRow.modelData]
                        on: ruleRow.modelData < page.clipboard.clean_rule_enabled.length
                            && page.clipboard.clean_rule_enabled[ruleRow.modelData]
                        onSwitched: (wanted) => page.clipboard.toggle_clean_rule(
                            ruleRow.modelData, wanted)
                    }

                    IconButton {
                        theme: page.theme
                        source: "edit-delete"
                        size: page.theme.iconSmall
                        visible: ruleRow.yours
                        text: "Remove this rule"
                        onClicked: page.clipboard.remove_clean_rule(ruleRow.modelData)
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                Layout.topMargin: page.theme.gapSnug
                text: "A site's rules reach its subdomains and nobody else's, so switching a "
                      + "name off for one site leaves it alone everywhere else."
                font.pixelSize: page.theme.textFine
                color: page.theme.mutedText
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: page.theme.gapSnug

                TextField {
                    id: cleanDomain
                    Layout.fillWidth: true
                    placeholderText: "Site, or empty for every site"
                    placeholderTextColor: page.theme.mutedText
                    font.pixelSize: page.theme.textBody
                    color: page.theme.primaryText
                    selectionColor: page.theme.selected
                    selectedTextColor: page.theme.primaryText
                    background: Rectangle {
                        radius: page.theme.radiusSmall
                        color: page.theme.sunken
                        border.width: cleanDomain.activeFocus ? 1 : 0
                        border.color: page.theme.accent
                    }
                }

                TextField {
                    id: cleanParameter
                    Layout.preferredWidth: 110
                    placeholderText: "Parameter"
                    placeholderTextColor: page.theme.mutedText
                    font.pixelSize: page.theme.textBody
                    color: page.theme.primaryText
                    selectionColor: page.theme.selected
                    selectedTextColor: page.theme.primaryText
                    onAccepted: addRule.clicked()
                    background: Rectangle {
                        radius: page.theme.radiusSmall
                        color: page.theme.sunken
                        border.width: cleanParameter.activeFocus ? 1 : 0
                        border.color: page.theme.accent
                    }
                }

                PillButton {
                    id: addRule
                    theme: page.theme
                    text: "Add"
                    onClicked: {
                        if (page.clipboard.add_clean_rule(cleanDomain.text, cleanParameter.text)) {
                            cleanDomain.clear()
                            cleanParameter.clear()
                        }
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                visible: page.clipboard.clean_rule_notice.length > 0
                text: page.clipboard.clean_rule_notice
                font.pixelSize: page.theme.textSmall
                color: page.theme.ember
                wrapMode: Text.WordWrap
            }
        }

        UtilitySwitch {
            theme: page.theme
            features: page.features
            shows: page.shows
            switchedOn: page.switchedOn
            feature: "clipboard-transform"
        }

        UtilitySwitch {
            theme: page.theme
            features: page.features
            shows: page.shows
            switchedOn: page.switchedOn
            feature: "clipboard-auto-clear"
        }

        ChoiceRow {
            theme: page.theme
            visible: page.switchedOn("clipboard-auto-clear")
            title: "Empty the clipboard after"
            detail: "Clears what is still pasteable. Saved entries are left alone, and this works with the history switched off."
            current: page.clipboard.clear_after
            choices: [
                { label: "Never", value: 0 },
                { label: "20s", value: 20 },
                { label: "1m", value: 60 },
                { label: "5m", value: 300 },
                { label: "30m", value: 1800 }
            ]
            onPicked: (value) => page.clipboard.choose_clear_after(value)
        }

        SettingRow {
            theme: page.theme
            visible: page.switchedOn("clipboard-auto-clear")
            title: "Empty it when the machine suspends"
            detail: "Announced by logind just before going to sleep."
            on: page.clipboard.clear_on_suspend
            onToggled: (value) => page.clipboard.choose_clear_on_suspend(value)
        }

        SettingRow {
            theme: page.theme
            visible: page.switchedOn("clipboard-auto-clear")
            title: "Empty it when the screen locks"
            detail: "There is no signal for the displays turning off, so that one is not offered rather than approximated."
            on: page.clipboard.clear_on_screen_lock
            onToggled: (value) => page.clipboard.choose_clear_on_screen_lock(value)
        }

        Label {
            Layout.fillWidth: true
            visible: page.switchedOn("clipboard-auto-clear")
                     && (page.clipboard.clear_after > 0
                         || page.clipboard.clear_on_suspend
                         || page.clipboard.clear_on_screen_lock)
            text: "Plasma's own clipboard puts the content straight back whenever anything "
                  + "empties it. Until Prevent empty clipboard is turned off in System "
                  + "Settings under Clipboard, none of this has any visible effect."
            font.pixelSize: page.theme.textBody
            color: page.theme.secondaryText
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: page.theme.gapSnug
            visible: page.clipboard.klipper_waiting > 0 && page.clipboard.available

            Label {
                text: "Take over from Plasma"
                font.pixelSize: page.theme.textStrong
                font.bold: true
                color: page.theme.primaryText
            }

            Label {
                Layout.fillWidth: true
                text: "Plasma's own clipboard has " + page.clipboard.klipper_waiting
                      + " entries saved. They can be adopted here, keeping the times they "
                      + "already had. Nothing is written to Plasma's file. Turn its history "
                      + "off in System Settings under Clipboard so the two stop competing."
                font.pixelSize: page.theme.textBody
                color: page.theme.secondaryText
                wrapMode: Text.WordWrap
            }

            PillButton {
                theme: page.theme
                Layout.fillWidth: true
                text: "Adopt " + page.clipboard.klipper_waiting + " entries"
                onClicked: page.clipboard.adopt_klipper_history()
            }
        }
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
        hub: page.hub
        shows: page.shows
        switchedOn: page.switchedOn
        open: page.openSection === "ENERGY"
        onToggled: page.openSection = open ? "" : "ENERGY"
    }

    ToolsSettings {
        theme: page.theme
        hub: page.hub
        shows: page.shows
        open: page.openSection === "TOOLS"
        onToggled: page.openSection = open ? "" : "TOOLS"
    }

    StartupSettings {
        theme: page.theme
        hub: page.hub
        open: page.openSection === "STARTUP"
        onToggled: page.openSection = open ? "" : "STARTUP"
    }

    AboutSettings {
        theme: page.theme
        hub: page.hub
        open: page.openSection === "ABOUT"
        onToggled: page.openSection = open ? "" : "ABOUT"
    }
}
