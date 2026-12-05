import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.layershell as LayerShell
import org.kde.kirigami as Kirigami
import "../Shared"

/// Every global shortcut, over the whole screen with the pointer. The surface covers the screen
/// so a click beside the card can close it.
Window {
    id: guideWindow

    required property var theme
    required property var guide
    /// Installed and switched on.
    required property bool allowed

    readonly property int columnCount: card.width >= 1000 ? 3 : (card.width >= 640 ? 2 : 1)
    readonly property var laidOut: JSON.parse(guideWindow.guide.columns)

    function relayOut() {
        guideWindow.guide.lay_out(search.text, guideWindow.columnCount)
    }

    width: 1280
    height: 800
    visible: guideWindow.allowed && guideWindow.guide.open
    color: "transparent"
    // Declared inside the panel's window, which would otherwise make this its transient child,
    // and a transient of a hidden window is never mapped.
    transientParent: null

    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                             | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand
    LayerShell.Window.scope: "kavverna-guide"
    // Unlike the panel, nothing pins this to a screen: the compositor puts it where the pointer is.
    LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromCompositor

    onVisibleChanged: {
        if (visible) {
            search.text = ""
            guideWindow.relayOut()
            Qt.callLater(() => {
                guideWindow.requestActivate()
                search.forceActiveFocus()
            })
        }
    }
    onColumnCountChanged: guideWindow.relayOut()
    // Switched off while open, it closes, so switching it back on does not bring it back unasked.
    onAllowedChanged: if (!guideWindow.allowed) guideWindow.guide.close()

    Shortcut {
        sequence: "Escape"
        onActivated: {
            if (search.text.length > 0) {
                search.text = ""
                guideWindow.relayOut()
            } else {
                guideWindow.guide.close()
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: guideWindow.theme.scrim

        MouseArea {
            anchors.fill: parent
            onClicked: guideWindow.guide.close()
        }
    }

    Rectangle {
        id: card

        anchors.centerIn: parent
        width: Math.min(parent.width - 96, 1240)
        height: Math.min(parent.height - 96, body.implicitHeight + guideWindow.theme.pad * 2)
        radius: guideWindow.theme.radiusSurface
        color: guideWindow.theme.surface
        border.width: 1
        border.color: guideWindow.theme.hairline

        // A click on the card is not a click outside it.
        MouseArea {
            anchors.fill: parent
        }

        ColumnLayout {
            id: body

            anchors.fill: parent
            anchors.margins: guideWindow.theme.pad
            spacing: guideWindow.theme.pad

            RowLayout {
                Layout.fillWidth: true
                spacing: guideWindow.theme.gap

                Kirigami.Icon {
                    source: "input-keyboard"
                    implicitWidth: guideWindow.theme.iconLarge
                    implicitHeight: guideWindow.theme.iconLarge
                    isMask: true
                    color: guideWindow.theme.accent
                }

                Label {
                    text: "Shortcuts"
                    font.pixelSize: guideWindow.theme.textTitle
                    font.bold: true
                    color: guideWindow.theme.primaryText
                }

                TextField {
                    id: search

                    Layout.fillWidth: true
                    Layout.leftMargin: guideWindow.theme.gap
                    placeholderText: "Search"
                    placeholderTextColor: guideWindow.theme.mutedText
                    font.pixelSize: guideWindow.theme.textBody
                    color: guideWindow.theme.primaryText
                    selectionColor: guideWindow.theme.selected
                    selectedTextColor: guideWindow.theme.primaryText
                    onTextEdited: guideWindow.relayOut()
                    background: Rectangle {
                        radius: guideWindow.theme.radiusSmall
                        color: guideWindow.theme.sunken
                        border.width: search.activeFocus ? 1 : 0
                        border.color: guideWindow.theme.accent
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                visible: !guideWindow.guide.reading && guideWindow.guide.matches === 0
                text: guideWindow.guide.unreachable ? "The desktop did not list its shortcuts"
                    : search.text.length > 0 ? "No shortcut matches" : "No global shortcuts"
                font.pixelSize: guideWindow.theme.textBody
                color: guideWindow.theme.secondaryText
            }

            ScrollView {
                id: scroller

                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: columns.implicitHeight
                contentWidth: availableWidth
                clip: true
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                RowLayout {
                    id: columns

                    width: scroller.availableWidth
                    spacing: guideWindow.theme.pad * 2

                    Repeater {
                        model: guideWindow.laidOut

                        ColumnLayout {
                            id: column

                            required property var modelData

                            Layout.alignment: Qt.AlignTop
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            spacing: guideWindow.theme.pad

                            Repeater {
                                model: column.modelData

                                ColumnLayout {
                                    id: group

                                    required property var modelData

                                    Layout.fillWidth: true
                                    spacing: guideWindow.theme.gapTight

                                    SectionLabel {
                                        theme: guideWindow.theme
                                        Layout.fillWidth: true
                                        text: group.modelData.component.toUpperCase()
                                        elide: Text.ElideRight
                                    }

                                    Repeater {
                                        model: group.modelData.entries

                                        RowLayout {
                                            id: entry

                                            required property var modelData

                                            Layout.fillWidth: true
                                            spacing: guideWindow.theme.gapSnug

                                            Label {
                                                Layout.fillWidth: true
                                                text: entry.modelData.action
                                                font.pixelSize: guideWindow.theme.textBody
                                                color: guideWindow.theme.primaryText
                                                elide: Text.ElideRight
                                            }

                                            Repeater {
                                                model: entry.modelData.keys

                                                Rectangle {
                                                    id: chip

                                                    required property string modelData

                                                    implicitWidth: keyText.implicitWidth + guideWindow.theme.gapSnug * 2
                                                    implicitHeight: keyText.implicitHeight + guideWindow.theme.gapTight
                                                    radius: guideWindow.theme.radiusSmall
                                                    color: guideWindow.theme.control

                                                    Label {
                                                        id: keyText
                                                        anchors.centerIn: parent
                                                        text: chip.modelData
                                                        font.pixelSize: guideWindow.theme.textSmall
                                                        color: guideWindow.theme.secondaryText
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
