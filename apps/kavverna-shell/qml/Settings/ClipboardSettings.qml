import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var features
    required property var clipboard
    required property var shows
    required property var switchedOn
    property bool cleanRulesOpen: false

    title: "CLIPBOARD"
    detail: "History, what is skipped, emptying, URL rules, transform"
    spacing: section.theme.pad
    visible: section.shows("clipboard-history") || section.shows("clipboard-auto-clear")
             || section.shows("clean-url") || section.shows("clipboard-transform")

    SettingRow {
        theme: section.theme
        visible: section.shows("clipboard-history")
        title: "Save clipboard history"
        detail: "Everything stays on this machine and can be cleared at any time."
        on: section.clipboard.enabled
        onToggled: (value) => section.clipboard.enable(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.shows("clipboard-history") && section.clipboard.enabled
        title: "Also save copied images and files"
        detail: "Images join the history, and files are remembered by where they are."
        on: section.clipboard.images_and_files
        onToggled: (value) => section.clipboard.choose_images_and_files(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.shows("clipboard-history") && section.clipboard.enabled
        title: "Skip text that looks sensitive"
        detail: "Leaves out short strings with no spaces that read like passwords, tokens or keys. Anything an application marks as a secret is never read at all."
        on: section.clipboard.skip_sensitive
        onToggled: (value) => section.clipboard.choose_skip_sensitive(value)
    }

    ChoiceRow {
        theme: section.theme
        visible: section.shows("clipboard-history") && section.clipboard.enabled
        title: "Keep at most"
        detail: "Entries, newest first. Pinned entries do not count toward this."
        current: section.clipboard.limit
        choices: [
            { label: "20", value: 20 },
            { label: "50", value: 50 },
            { label: "100", value: 100 },
            { label: "500", value: 500 },
            { label: "\u221e", value: 0 }
        ]
        onPicked: (value) => section.clipboard.choose_limit(value)
    }

    // The ages come from the view, which refuses any other: a stray number here would
    // delete history.
    ChoiceRow {
        theme: section.theme
        visible: section.shows("clipboard-history") && section.clipboard.enabled
        title: "Keep entries for"
        detail: "Older entries are deleted. Pinned entries are kept however old they are."
        current: section.clipboard.keep_days
        choices: section.clipboard.keep_days_choices.map((days) => ({
            label: days === 0 ? "Forever" : days === 1 ? "1 day" : days + " days",
            value: days
        }))
        onPicked: (value) => section.clipboard.choose_keep_days(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.shows("clean-url")
        title: "Take the tracking out of copied links"
        detail: "Removes campaign and click parameters the moment a link reaches the clipboard, and leaves everything else exactly as it was. Never touches a copy that carries formatting or files."
        on: section.clipboard.clean_links
        onToggled: (value) => section.clipboard.choose_clean_links(value)
    }

    PillButton {
        theme: section.theme
        Layout.fillWidth: true
        visible: section.shows("clean-url")
        text: section.cleanRulesOpen ? "Hide URL rules" : "Edit URL rules…"
        onClicked: section.cleanRulesOpen = !section.cleanRulesOpen
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: section.shows("clean-url") && section.cleanRulesOpen
        spacing: section.theme.gapSnug

        /// Seventy-odd built-in rules are a wall rather than a list, so the ones nobody
        /// has touched stay out of the way: what is shown is what was switched off, what
        /// was added by hand, and whatever the search finds.
        readonly property var shown: {
            const found = []
            const wanted = ruleSearch.text.trim().toLowerCase()
            for (let at = 0; at < section.clipboard.clean_rule_parameters.length; at += 1) {
                const name = section.clipboard.clean_rule_parameters[at].toLowerCase()
                const site = section.clipboard.clean_rule_scopes[at].toLowerCase()
                const off = !section.clipboard.clean_rule_enabled[at]
                const mine = section.clipboard.clean_rule_custom[at]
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
            placeholderText: "Search " + section.clipboard.clean_rule_parameters.length
                             + " rules by name or site"
            placeholderTextColor: section.theme.mutedText
            font.pixelSize: section.theme.textBody
            color: section.theme.primaryText
            selectionColor: section.theme.selected
            selectedTextColor: section.theme.primaryText
            background: Rectangle {
                radius: section.theme.radiusSmall
                color: section.theme.sunken
                border.width: ruleSearch.activeFocus ? 1 : 0
                border.color: section.theme.accent
            }
        }

        Label {
            Layout.fillWidth: true
            text: ruleSearch.text.trim().length > 0
                  ? parent.shown.length + " found"
                  : (parent.shown.length === 0
                     ? "Every rule is on. Search to find one and switch it off."
                     : "Switched off or added by you. Search to reach the rest.")
            font.pixelSize: section.theme.textSmall
            color: section.theme.secondaryText
            wrapMode: Text.WordWrap
        }

        Repeater {
            model: parent.shown

            delegate: RowLayout {
                id: ruleRow
                required property int modelData
                readonly property bool yours:
                    modelData < section.clipboard.clean_rule_custom.length
                    && section.clipboard.clean_rule_custom[modelData]

                Layout.fillWidth: true
                spacing: section.theme.gapSnug

                Tick {
                    Layout.fillWidth: true
                    theme: section.theme
                    text: section.clipboard.clean_rule_scopes[ruleRow.modelData] + " · "
                          + section.clipboard.clean_rule_parameters[ruleRow.modelData]
                    on: ruleRow.modelData < section.clipboard.clean_rule_enabled.length
                        && section.clipboard.clean_rule_enabled[ruleRow.modelData]
                    onSwitched: (wanted) => section.clipboard.toggle_clean_rule(
                        ruleRow.modelData, wanted)
                }

                IconButton {
                    theme: section.theme
                    source: "edit-delete"
                    size: section.theme.iconSmall
                    visible: ruleRow.yours
                    text: "Remove this rule"
                    onClicked: section.clipboard.remove_clean_rule(ruleRow.modelData)
                }
            }
        }

        Label {
            Layout.fillWidth: true
            Layout.topMargin: section.theme.gapSnug
            text: "A site's rules reach its subdomains and nobody else's, so switching a "
                  + "name off for one site leaves it alone everywhere else."
            font.pixelSize: section.theme.textFine
            color: section.theme.mutedText
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: section.theme.gapSnug

            TextField {
                id: cleanDomain
                Layout.fillWidth: true
                placeholderText: "Site, or empty for every site"
                placeholderTextColor: section.theme.mutedText
                font.pixelSize: section.theme.textBody
                color: section.theme.primaryText
                selectionColor: section.theme.selected
                selectedTextColor: section.theme.primaryText
                background: Rectangle {
                    radius: section.theme.radiusSmall
                    color: section.theme.sunken
                    border.width: cleanDomain.activeFocus ? 1 : 0
                    border.color: section.theme.accent
                }
            }

            TextField {
                id: cleanParameter
                Layout.preferredWidth: 110
                placeholderText: "Parameter"
                placeholderTextColor: section.theme.mutedText
                font.pixelSize: section.theme.textBody
                color: section.theme.primaryText
                selectionColor: section.theme.selected
                selectedTextColor: section.theme.primaryText
                onAccepted: addRule.clicked()
                background: Rectangle {
                    radius: section.theme.radiusSmall
                    color: section.theme.sunken
                    border.width: cleanParameter.activeFocus ? 1 : 0
                    border.color: section.theme.accent
                }
            }

            PillButton {
                id: addRule
                theme: section.theme
                text: "Add"
                onClicked: {
                    if (section.clipboard.add_clean_rule(cleanDomain.text, cleanParameter.text)) {
                        cleanDomain.clear()
                        cleanParameter.clear()
                    }
                }
            }
        }

        Label {
            Layout.fillWidth: true
            visible: section.clipboard.clean_rule_notice.length > 0
            text: section.clipboard.clean_rule_notice
            font.pixelSize: section.theme.textSmall
            color: section.theme.ember
            wrapMode: Text.WordWrap
        }
    }

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "clipboard-transform"
    }

    UtilitySwitch {
        theme: section.theme
        features: section.features
        shows: section.shows
        switchedOn: section.switchedOn
        feature: "clipboard-auto-clear"
    }

    ChoiceRow {
        theme: section.theme
        visible: section.switchedOn("clipboard-auto-clear")
        title: "Empty the clipboard after"
        detail: "Clears what is still pasteable. Saved entries are left alone, and this works with the history switched off."
        current: section.clipboard.clear_after
        choices: [
            { label: "Never", value: 0 },
            { label: "20s", value: 20 },
            { label: "1m", value: 60 },
            { label: "5m", value: 300 },
            { label: "30m", value: 1800 }
        ]
        onPicked: (value) => section.clipboard.choose_clear_after(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.switchedOn("clipboard-auto-clear")
        title: "Empty it when the machine suspends"
        detail: "Announced by logind just before going to sleep."
        on: section.clipboard.clear_on_suspend
        onToggled: (value) => section.clipboard.choose_clear_on_suspend(value)
    }

    SettingRow {
        theme: section.theme
        visible: section.switchedOn("clipboard-auto-clear")
        title: "Empty it when the screen locks"
        detail: "There is no signal for the displays turning off, so that one is not offered rather than approximated."
        on: section.clipboard.clear_on_screen_lock
        onToggled: (value) => section.clipboard.choose_clear_on_screen_lock(value)
    }

    Label {
        Layout.fillWidth: true
        visible: section.switchedOn("clipboard-auto-clear")
                 && (section.clipboard.clear_after > 0
                     || section.clipboard.clear_on_suspend
                     || section.clipboard.clear_on_screen_lock)
        text: "Plasma's own clipboard puts the content straight back whenever anything "
              + "empties it. Until Prevent empty clipboard is turned off in System "
              + "Settings under Clipboard, none of this has any visible effect."
        font.pixelSize: section.theme.textBody
        color: section.theme.secondaryText
        wrapMode: Text.WordWrap
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: section.theme.gapSnug
        visible: section.clipboard.klipper_waiting > 0 && section.clipboard.available

        Label {
            text: "Take over from Plasma"
            font.pixelSize: section.theme.textStrong
            font.bold: true
            color: section.theme.primaryText
        }

        Label {
            Layout.fillWidth: true
            text: "Plasma's own clipboard has " + section.clipboard.klipper_waiting
                  + " entries saved. They can be adopted here, keeping the times they "
                  + "already had. Nothing is written to Plasma's file. Turn its history "
                  + "off in System Settings under Clipboard so the two stop competing."
            font.pixelSize: section.theme.textBody
            color: section.theme.secondaryText
            wrapMode: Text.WordWrap
        }

        PillButton {
            theme: section.theme
            Layout.fillWidth: true
            text: "Adopt " + section.clipboard.klipper_waiting + " entries"
            onClicked: section.clipboard.adopt_klipper_history()
        }
    }
}
