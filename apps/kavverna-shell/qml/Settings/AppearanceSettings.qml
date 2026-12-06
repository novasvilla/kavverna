import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var themeChoice
    required property var shows

    title: "APPEARANCE"
    detail: "Theme and light or dark"
    spacing: section.theme.pad

    ColumnLayout {
        Layout.fillWidth: true
        spacing: section.theme.gapSnug
        visible: section.shows("themes")

        Label {
            text: "Theme"
            font.pixelSize: section.theme.textStrong
            font.bold: true
            color: section.theme.primaryText
        }

        Repeater {
            model: [
                { id: "torch", label: "Torch",
                  line: "The cavern as it has always been, lit warm." },
                { id: "tide", label: "Tide",
                  line: "The cave flooded: deep blue water, a cold bright flame." },
                { id: "ember", label: "Ember",
                  line: "The cave burning down: red heat, clay in daylight." }
            ]

            delegate: Pressable {
                id: themeRow
                required property var modelData
                readonly property bool current: section.themeChoice.theme_name === modelData.id
                readonly property var shade:
                    section.theme.palettes[modelData.id][section.theme.dark ? "dark" : "light"]

                Layout.fillWidth: true
                theme: section.theme
                text: modelData.label

                Accessible.role: Accessible.RadioButton
                Accessible.checkable: true
                Accessible.checked: themeRow.current
                Accessible.description: modelData.line

                onClicked: section.themeChoice.choose_theme(themeRow.modelData.id)

                contentItem: RowLayout {
                    spacing: section.theme.gapSnug

                    RadioMark {
                        theme: section.theme
                        chosen: themeRow.current
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Label {
                            text: themeRow.modelData.label
                            font.pixelSize: section.theme.textBody
                            font.bold: themeRow.current
                            color: section.theme.primaryText
                        }

                        Label {
                            Layout.fillWidth: true
                            text: themeRow.modelData.line
                            font.pixelSize: section.theme.textSmall
                            color: section.theme.secondaryText
                            wrapMode: Text.WordWrap
                        }
                    }

                    Row {
                        spacing: section.theme.gapTight

                        Repeater {
                            model: [themeRow.shade.accent, themeRow.shade.surface,
                                    themeRow.shade.primaryText]

                            delegate: Rectangle {
                                required property var modelData
                                width: 14
                                height: 14
                                radius: 4
                                color: modelData
                                border.width: 1
                                border.color: section.theme.hairline
                            }
                        }

                        // An inside joke living on the blue theme; the text stays exactly as
                        // it is. Drawn in the window because a ToolTip popup is unreliable
                        // over a layer surface, and inside this plain Row so the RowLayout
                        // around it does not try to lay the bubble out as a cell.
                        Rectangle {
                            visible: themeRow.modelData.id === "tide" && themeRow.hovered
                            anchors.bottom: parent.top
                            anchors.bottomMargin: 2
                            anchors.right: parent.right
                            width: quip.implicitWidth + 16
                            height: quip.implicitHeight + 10
                            radius: section.theme.radiusSmall
                            color: section.theme.surface
                            border.width: 1
                            border.color: section.theme.hairline

                            Label {
                                id: quip
                                anchors.centerIn: parent
                                text: "Ian P. Mode ;-)"
                                font.pixelSize: section.theme.textSmall
                                color: section.theme.primaryText
                            }
                        }
                    }
                }
            }
        }
    }

    ChoiceRow {
        theme: section.theme
        title: "Appearance"
        detail: "Follow the desktop, or pick a side."
        choices: [
            { label: "Follow", value: 0 },
            { label: "Dark", value: 1 },
            { label: "Light", value: 2 }
        ]
        current: section.themeChoice.appearance
        onPicked: (value) => section.themeChoice.choose_appearance(value)
    }
}
