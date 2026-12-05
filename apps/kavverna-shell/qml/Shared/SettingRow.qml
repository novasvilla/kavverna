import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: row

    required property var theme
    property alias title: titleLabel.text
    property alias detail: detailLabel.text
    property bool on: false
    signal toggled(bool value)

    Layout.fillWidth: true
    spacing: row.theme.gap

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 1

        // Filling, or a row with no detail stays as narrow as its title and the switch sits
        // beside the words instead of at the edge.
        Label {
            id: titleLabel
            Layout.fillWidth: true
            font.pixelSize: row.theme.textStrong
            font.bold: true
            color: row.theme.primaryText
        }

        Label {
            id: detailLabel
            font.pixelSize: row.theme.textBody
            color: row.theme.secondaryText
            wrapMode: Text.WordWrap
            Layout.fillWidth: true
            visible: text.length > 0
        }
    }

    Toggle {
        theme: row.theme
        text: row.title
        on: row.on
        onSwitched: (wanted) => row.toggled(wanted)
    }
}
