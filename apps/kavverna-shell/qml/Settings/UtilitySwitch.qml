import QtQuick
import "../Shared"

/// A utility's own switch, under the name the catalogue gives it.
SettingRow {
    id: utility

    required property var features
    required property var shows
    required property var switchedOn
    required property string feature

    visible: utility.shows(utility.feature)
    title: utility.features.titles[utility.features.ids.indexOf(utility.feature)] ?? ""
    on: utility.switchedOn(utility.feature)
    onToggled: (value) => utility.features.choose_switched_on(utility.feature, value)
}
