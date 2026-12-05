import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.layershell as LayerShell
import org.kde.kirigami as Kirigami
import "../Shared"

/// Dictation at the bottom of the screen the person was typing on: the torch, the words as
/// they arrive, and how long it has been listening.
Window {
    id: pill

    required property var theme
    required property var view
    /// Answers a screen by name, the panel's own lookup.
    required property var screenNamed

    // The numbering DictationView gives each phase.
    readonly property int loading: 2
    readonly property int listening: 3
    readonly property int thinking: 4
    readonly property int pasted: 5
    readonly property int copied: 6

    readonly property bool shown: pill.view.phase >= pill.loading && pill.view.phase <= pill.copied
    property bool present: false

    // What the pill last showed, held through the fade once the view has gone back to idle.
    property int stage: 0
    property string settled: ""
    property string tentative: ""
    property int elapsed: 0

    Binding on stage { when: pill.shown; value: pill.view.phase; restoreMode: Binding.RestoreNone }
    Binding on settled { when: pill.shown; value: pill.view.settled; restoreMode: Binding.RestoreNone }
    Binding on tentative { when: pill.shown; value: pill.view.tentative; restoreMode: Binding.RestoreNone }
    Binding on elapsed { when: pill.shown; value: pill.view.elapsed; restoreMode: Binding.RestoreNone }

    readonly property bool delivered: pill.stage === pill.pasted || pill.stage === pill.copied

    // A mapped layer surface keeps the output it was created with, so the screen is chosen
    // while the pill is still hidden and never moves under it.
    function follow() {
        if (pill.shown) {
            pill.screen = pill.screenNamed(pill.view.output)
        }
        pill.present = pill.shown
    }

    onShownChanged: pill.follow()
    // Back to rest once the fade is over, whichever phase ended the dictation.
    onVisibleChanged: {
        if (!pill.visible) {
            pill.stage = 0
        }
    }
    Component.onCompleted: pill.follow()

    function clock(seconds) {
        const rest = seconds % 60
        return Math.floor(seconds / 60) + ":" + (rest < 10 ? "0" : "") + rest
    }

    function escaped(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                   .replace(/\n/g, "<br>")
    }

    // StyledText takes a colour by name only, so the muted text's alpha is written out.
    function hex(colour) {
        const two = (part) => {
            const digits = Math.round(part * 255).toString(16)
            return digits.length < 2 ? "0" + digits : digits
        }
        return "#" + two(colour.a) + two(colour.r) + two(colour.g) + two(colour.b)
    }

    function words(settled, tentative) {
        if (tentative.length === 0) {
            return pill.escaped(settled)
        }
        const joint = settled.length > 0 && !/\s$/.test(settled) && !/^\s/.test(tentative)
            ? " " : ""
        return pill.escaped(settled) + joint + "<font color=\"" + pill.hex(pill.theme.mutedText)
            + "\">" + pill.escaped(tentative) + "</font>"
    }

    readonly property int edge: pill.theme.pad * 4

    width: Math.min(640, (pill.screen ? pill.screen.width : 640) - 2 * pill.edge)
    height: frame.implicitHeight
    visible: pill.present || frame.opacity > 0
    color: "transparent"
    // Declared inside the panel's window, which would otherwise make this its transient
    // child, and a transient of a hidden window is never mapped.
    transientParent: null

    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom
    LayerShell.Window.margins: Qt.rect(0, 0, 0, pill.edge)
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
    LayerShell.Window.scope: "kavverna-dictation"
    LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

    FontMetrics {
        id: metrics
        font.pixelSize: pill.theme.textStrong
    }

    Rectangle {
        id: frame

        anchors.fill: parent
        implicitHeight: row.implicitHeight + 2 * pill.theme.pad
        radius: pill.theme.radiusSurface
        color: pill.theme.surface
        opacity: pill.present ? 1 : 0

        Behavior on opacity {
            NumberAnimation { duration: pill.theme.motionQuick; easing.type: Easing.OutCubic }
        }

        // Raised on the panel's own surface, as a card sits in the panel: alone over somebody
        // else's window the translucent raised colour would be no colour at all.
        Rectangle {
            anchors.fill: parent
            radius: pill.theme.radiusSurface
            color: pill.theme.raised
            border.width: 1
            border.color: pill.theme.hairline
        }

        RowLayout {
            id: row

            anchors.fill: parent
            anchors.margins: pill.theme.pad
            spacing: pill.theme.gap

            TorchMark {
                Layout.alignment: Qt.AlignVCenter
                theme: pill.theme
                level: pill.view.level
                listening: pill.stage === pill.listening
                thinking: pill.present && pill.stage === pill.thinking
                silent: pill.view.silent && pill.stage === pill.listening
            }

            Item {
                id: page

                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter
                implicitHeight: Math.min(spoken.implicitHeight,
                                         Math.ceil(metrics.lineSpacing * 3))
                Layout.minimumHeight: Math.ceil(metrics.lineSpacing)
                clip: true

                // Anchored to the bottom so the newest words stay in view and older lines
                // scroll away above.
                Text {
                    id: spoken

                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    text: pill.words(pill.settled, pill.tentative)
                    textFormat: Text.StyledText
                    wrapMode: Text.Wrap
                    font.pixelSize: pill.theme.textStrong
                    color: pill.theme.primaryText
                }

                Rectangle {
                    id: sweep

                    width: Math.round(page.width * 0.35)
                    height: page.height
                    x: -width
                    visible: sweeping.running
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: Qt.alpha(pill.theme.glow, 0) }
                        GradientStop { position: 0.5; color: pill.theme.glow }
                        GradientStop { position: 1; color: Qt.alpha(pill.theme.glow, 0) }
                    }

                    SequentialAnimation {
                        id: sweeping

                        running: pill.present && pill.stage === pill.thinking
                                 && pill.theme.motionCalm > 0
                        loops: Animation.Infinite

                        NumberAnimation {
                            target: sweep; property: "x"
                            from: -sweep.width; to: page.width
                            duration: pill.theme.motionCalm * 2
                            easing.type: Easing.InOutSine
                        }
                        PauseAnimation { duration: pill.theme.motionCalm }
                    }
                }
            }

            Label {
                Layout.alignment: Qt.AlignVCenter
                visible: !pill.delivered
                text: pill.clock(pill.elapsed)
                font.pixelSize: pill.theme.textBody
                font.features: { "tnum": 1 }
                color: pill.theme.secondaryText
            }

            IconButton {
                Layout.alignment: Qt.AlignVCenter
                visible: !pill.delivered
                theme: pill.theme
                source: "dialog-cancel"
                text: "Cancel"
                onClicked: pill.view.cancel()
            }

            Kirigami.Icon {
                Layout.alignment: Qt.AlignVCenter
                Layout.preferredWidth: pill.theme.buttonHeightCompact
                Layout.preferredHeight: pill.theme.iconMedium
                visible: pill.delivered
                source: pill.stage === pill.copied ? "edit-copy" : "dialog-ok-apply"
                isMask: true
                color: pill.theme.accent
            }
        }
    }
}
