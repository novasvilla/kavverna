import QtQuick
import org.kde.layershell as LayerShell

/// Dictation at the bottom of the screen the person was typing on. The window keeps one size
/// for the whole dictation and the capsule moves inside it, so the surface is never resized
/// or remapped between phases.
Window {
    id: pill

    required property var theme
    required property var view
    /// Answers a screen by name, the panel's own lookup.
    required property var screenNamed

    readonly property bool shown: [capsule.loading, capsule.listening, capsule.thinking,
                                   capsule.pasted, capsule.copied, capsule.muted]
                                  .includes(pill.view.phase)
    property bool present: false

    // What the pill last showed, held through the exit once the view has gone back to idle.
    property int stage: 0
    property string settled: ""
    property string tentative: ""
    property string notice: ""
    property int elapsed: 0
    // The clock counts here rather than from the view: a slow live pass holds every update back.
    property real listeningSince: 0

    // Copied by hand rather than bound with a `when`: a bound value changing in the same
    // update as its condition is written once more on its way out, and the exit would show idle.
    function follow() {
        if (pill.shown) {
            // A mapped layer surface keeps the output it was created with, so the screen is
            // chosen while the pill is still hidden and never moves under it.
            if (!pill.visible) {
                pill.screen = pill.screenNamed(pill.view.output)
            }
            if (pill.view.phase === capsule.listening && pill.listeningSince === 0) {
                pill.listeningSince = Date.now()
                pill.elapsed = 0
            }
            pill.stage = pill.view.phase
            pill.settled = pill.view.settled
            pill.tentative = pill.view.tentative
            pill.notice = pill.view.notice
        }
        pill.present = pill.shown
    }

    // The view writes the words before the phase, so following each write at once would
    // empty the pill an instant before it leaves. Once per update, after the phase.
    Connections {
        target: pill.view

        // Cleared at once rather than in the deferred follow, which may only ever see the
        // next take's Listening after this one's.
        function onPhaseChanged() {
            if (pill.view.phase !== capsule.listening) {
                pill.listeningSince = 0
            }
            Qt.callLater(pill.follow)
        }
        function onSettledChanged() { Qt.callLater(pill.follow) }
        function onTentativeChanged() { Qt.callLater(pill.follow) }
        function onNoticeChanged() { Qt.callLater(pill.follow) }
    }

    Timer {
        interval: 250
        repeat: true
        running: pill.present && pill.stage === capsule.listening && pill.listeningSince > 0
        onTriggered: pill.elapsed = Math.floor((Date.now() - pill.listeningSince) / 1000)
    }

    Component.onCompleted: pill.follow()

    readonly property int edge: pill.theme.pad * 4
    readonly property int widest: Math.min(pill.theme.pillMaxWidth,
        (pill.screen ? pill.screen.width : pill.theme.pillMaxWidth) - 2 * pill.edge)

    width: capsule.implicitWidth
    height: capsule.implicitHeight
    visible: pill.present || capsule.reveal > 0
    color: "transparent"
    // Only the buttons take a click, and only while listening: the transparent room around the
    // capsule would otherwise swallow clicks meant for the window underneath.
    flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput
    // Declared inside the panel's window, which would otherwise make this its transient
    // child, and a transient of a hidden window is never mapped.
    transientParent: null

    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom
    LayerShell.Window.margins: Qt.rect(0, 0, 0, pill.edge - pill.theme.pillRoom)
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
    LayerShell.Window.scope: "kavverna-dictation"
    LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

    readonly property rect clicks: pill.view.phase === capsule.listening && pill.present
                                   ? capsule.clickable : Qt.rect(0, 0, 0, 0)
    onClicksChanged: pill.view.take_clicks(pill, Math.floor(pill.clicks.x),
        Math.floor(pill.clicks.y), Math.ceil(pill.clicks.width), Math.ceil(pill.clicks.height))

    DictationCapsule {
        id: capsule

        anchors.fill: parent
        theme: pill.theme
        maxWidth: pill.widest
        stage: pill.stage
        settled: pill.settled
        tentative: pill.tentative
        notice: pill.notice
        elapsed: pill.elapsed
        level: pill.view.level
        silent: pill.view.silent
        present: pill.present
        onFinishWanted: pill.view.finish()
        onCancelWanted: pill.view.cancel()
    }
}
