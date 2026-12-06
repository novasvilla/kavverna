import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import org.kde.kirigami as Kirigami
import "../Shared"

/// The pill itself: a capsule holding the campfire, the voice and the clock, widening for the
/// words as they arrive. Knows nothing of windows, so it can be drawn anywhere.
Item {
    id: capsule

    required property var theme
    property int stage: 0
    property string settled: ""
    property string tentative: ""
    /// Shown in place of the words until the first ones arrive.
    property string notice: ""
    property real level: 0
    property bool silent: false
    property int elapsed: 0
    property bool present: false
    property int maxWidth: capsule.theme.pillMaxWidth

    signal finishWanted()
    signal cancelWanted()

    // The numbering DictationView gives each phase.
    readonly property int loading: 2
    readonly property int listening: 3
    readonly property int thinking: 4
    readonly property int pasted: 5
    readonly property int copied: 6
    readonly property int muted: 9

    readonly property bool delivered: capsule.stage === capsule.pasted
                                      || capsule.stage === capsule.copied
    readonly property bool refused: capsule.stage === capsule.muted
    readonly property bool hearing: capsule.stage === capsule.loading
                                    || capsule.stage === capsule.listening

    /// 0 hidden, 1 in place. Opacity, scale and rise all follow it.
    property real reveal: 0

    readonly property bool motion: capsule.theme.motionCalm > 0

    onPresentChanged: {
        if (capsule.present) {
            leaving.stop()
            capsule.grow()
            entering.start()
        } else {
            entering.stop()
            leaving.start()
        }
    }

    NumberAnimation {
        id: entering
        target: capsule; property: "reveal"; to: 1
        duration: capsule.theme.motionEnter; easing.type: Easing.OutCubic
    }
    NumberAnimation {
        id: leaving
        target: capsule; property: "reveal"; to: 0
        duration: capsule.theme.motionExit; easing.type: Easing.InCubic
        // Gone, so the next dictation starts compact rather than as wide as this one ended.
        onFinished: capsule.reach = 0
    }

    // Microphone RMS mapped from -50 dB (nothing) to -10 dB (a raised voice), since the raw
    // amplitude of ordinary speech sits in the bottom tenth of its range.
    readonly property real loudness: {
        const decibels = 20 * Math.log10(Math.max(capsule.level, 0.000001))
        return Math.min(1, Math.max(0, (decibels + 50) / 40))
    }
    readonly property bool dim: capsule.refused || (capsule.silent && capsule.hearing)
    readonly property real wantedHeat: capsule.dim ? 0.12
        : capsule.stage === capsule.thinking || capsule.delivered ? 0.1
        : Math.max(0.15, capsule.loudness)

    /// Seconds on the one clock that moves the flame, its light and the meter.
    property real time: 0
    property real heat: 0.15
    /// The voice for the caveman's jaw: faster than the heat, so it opens and shuts on syllables.
    property real voice: 0
    // Under a murmur his mouth stays shut rather than trembling with the room.
    readonly property real wantedVoice: capsule.stage === capsule.listening && !capsule.dim
        ? Math.max(0, (capsule.loudness - 0.2) / 0.8) : 0
    readonly property real flicker: 0.9 + 0.1 * campfire.wave(capsule.time * 1.3, 7)

    onWantedHeatChanged: {
        if (!ticker.running) {
            capsule.heat = capsule.wantedHeat
        }
    }

    // One ticker for everything that moves, at most 30 times a second and only while shown.
    Timer {
        id: ticker
        interval: 33
        repeat: true
        running: capsule.motion && capsule.reveal > 0
        onTriggered: {
            capsule.time += interval / 1000
            // Quick to catch a voice and slow to let it go, so syllables do not make it pump.
            const rising = capsule.wantedHeat > capsule.heat
            capsule.heat += (capsule.wantedHeat - capsule.heat) * (rising ? 0.14 : 0.06)
            capsule.voice += (capsule.wantedVoice - capsule.voice) * 0.4
        }
    }

    function clock(seconds) {
        const rest = seconds % 60
        return Math.floor(seconds / 60) + ":" + (rest < 10 ? "0" : "") + rest
    }

    function escaped(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                   .replace(/\s*\n\s*/g, " ")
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
            return capsule.escaped(settled)
        }
        const joint = settled.length > 0 && !/\s$/.test(settled) && !/^\s/.test(tentative)
            ? " " : ""
        return capsule.escaped(settled) + joint + "<font color=\"" + capsule.hex(capsule.theme.secondaryText)
            + "\">" + capsule.escaped(tentative) + "</font>"
    }

    readonly property int inset: capsule.theme.pad
    readonly property int trailing: capsule.inset + capsule.theme.gapTight
    readonly property int slotWidth: meter.implicitWidth
    readonly property int controlsWidth: controls.implicitWidth + capsule.theme.gapSnug
    // Slides to nothing once listening ends, so the clock settles into the room the buttons
    // leave instead of jumping into it.
    property int controlsRoom: capsule.hearing ? capsule.controlsWidth : 0
    Behavior on controlsRoom {
        enabled: capsule.present && capsule.motion
        NumberAnimation { duration: capsule.theme.motionCalm; easing.type: Easing.OutCubic }
    }
    /// Where the buttons sit in the capsule's own coordinates, from the layout rather than the
    /// entrance's scale and rise, so it names where they will be clicked.
    readonly property rect clickable: Qt.rect(body.x + controls.x, body.y + controls.y,
                                              controls.width, controls.height)
    readonly property bool clockShown: !capsule.refused
    readonly property bool spoke: capsule.settled.length + capsule.tentative.length > 0
    readonly property bool hasWords: !capsule.refused
                                     && (capsule.spoke || capsule.notice.length > 0)
    readonly property int fixedWidth: capsule.inset + caveman.implicitWidth + capsule.theme.gapTight
        + campfire.implicitWidth + capsule.theme.gapSnug
        + capsule.slotWidth + capsule.trailing
        + (capsule.clockShown ? capsule.theme.gap + timeLabel.implicitWidth : 0)
        + capsule.controlsRoom
    readonly property int roomForWords: capsule.maxWidth - capsule.fixedWidth - capsule.theme.gap
    readonly property bool overflowing: spoken.implicitWidth > capsule.roomForWords
    readonly property int target: capsule.fixedWidth + (capsule.hasWords
        ? capsule.theme.gap + Math.min(Math.ceil(spoken.implicitWidth), capsule.roomForWords) : 0)

    // Only ever widens within one dictation: tentative words shrink between passes, and a
    // capsule that followed them would pulse.
    property int reach: 0
    onTargetChanged: capsule.grow()

    function grow() {
        if (!capsule.present || capsule.target <= capsule.reach) {
            return
        }
        if (capsule.reach === 0 || !capsule.motion) {
            widening.stop()
            body.width = capsule.target
        } else {
            widening.to = capsule.target
            widening.restart()
        }
        capsule.reach = capsule.target
    }

    NumberAnimation {
        id: widening
        target: body; property: "width"
        duration: capsule.theme.motionCalm; easing.type: Easing.OutCubic
    }

    implicitWidth: capsule.maxWidth + 2 * capsule.theme.pillRoom
    implicitHeight: capsule.theme.pillHeight + 2 * capsule.theme.pillRoom

    Item {
        id: body

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        height: capsule.theme.pillHeight
        opacity: capsule.reveal
        scale: 0.94 + 0.06 * capsule.reveal
        transform: Translate { y: Math.round(8 * (1 - capsule.reveal)) }

        RectangularShadow {
            anchors.fill: parent
            offset.y: 4
            radius: capsule.theme.pillRadius
            blur: 16
            color: capsule.theme.pillShadow
        }

        Rectangle {
            anchors.fill: parent
            radius: capsule.theme.pillRadius
            color: capsule.theme.pillGround
            border.width: capsule.theme.hairlineWidth
            border.color: capsule.theme.hairline
        }

        // The campfire's light falling across the capsule from its side.
        Shape {
            id: firelight

            readonly property real fromX: campfire.x + campfire.baseX
            readonly property real fromY: campfire.y + campfire.baseY

            anchors.fill: parent
            opacity: (0.45 + 0.55 * capsule.heat) * capsule.flicker * (capsule.dim ? 0.35 : 1)
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeWidth: -1
                fillGradient: RadialGradient {
                    centerX: firelight.fromX
                    centerY: firelight.fromY
                    centerRadius: capsule.theme.pillHeight * 2.4
                    focalX: firelight.fromX
                    focalY: firelight.fromY
                    GradientStop { position: 0; color: capsule.theme.firelight }
                    GradientStop { position: 0.2; color: Qt.alpha(capsule.theme.firelight, capsule.theme.firelight.a * 0.6) }
                    GradientStop { position: 0.45; color: Qt.alpha(capsule.theme.firelight, capsule.theme.firelight.a * 0.22) }
                    GradientStop { position: 0.7; color: Qt.alpha(capsule.theme.firelight, capsule.theme.firelight.a * 0.06) }
                    GradientStop { position: 1; color: Qt.alpha(capsule.theme.firelight, 0) }
                }

                PathRectangle {
                    width: body.width
                    height: body.height
                    radius: capsule.theme.pillRadius
                }
            }
        }

        Caveman {
            id: caveman
            x: capsule.inset
            y: campfire.y + campfire.height - caveman.height - 1
            theme: capsule.theme
            time: capsule.time
            voice: capsule.voice
            heat: capsule.heat
            resting: capsule.stage === capsule.thinking || capsule.delivered
            opacity: capsule.refused ? capsule.theme.gone : 1
        }

        Campfire {
            id: campfire
            x: caveman.x + caveman.width + capsule.theme.gapTight
            anchors.verticalCenter: parent.verticalCenter
            theme: capsule.theme
            time: capsule.time
            heat: capsule.heat
            flicker: capsule.flicker
            dim: capsule.dim
            sparking: capsule.motion && capsule.stage === capsule.listening && !capsule.dim
            banked: capsule.stage === capsule.thinking || capsule.delivered
        }

        Item {
            id: slot
            x: campfire.x + campfire.width + capsule.theme.gapSnug
            width: capsule.slotWidth
            height: parent.height

            VoiceMeter {
                id: meter
                anchors.centerIn: parent
                theme: capsule.theme
                time: capsule.time
                heat: capsule.dim ? 0 : capsule.heat
                thinking: capsule.stage === capsule.thinking
                opacity: capsule.delivered || capsule.refused ? 0 : 1
                Behavior on opacity {
                    NumberAnimation { duration: capsule.theme.motionQuick }
                }
            }

            Kirigami.Icon {
                anchors.centerIn: parent
                width: capsule.theme.iconLarge
                height: capsule.theme.iconLarge
                source: capsule.refused ? "microphone-sensitivity-muted"
                      : capsule.stage === capsule.copied ? "edit-copy" : "dialog-ok-apply"
                isMask: true
                color: capsule.refused ? capsule.theme.ember : capsule.theme.accent
                opacity: capsule.delivered || capsule.refused ? 1 : 0
                scale: 0.8 + 0.2 * opacity
                Behavior on opacity {
                    NumberAnimation { duration: capsule.theme.motionQuick; easing.type: Easing.OutCubic }
                }
            }
        }

        Item {
            id: page

            x: slot.x + slot.width + capsule.theme.gap
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, (capsule.clockShown ? timeLabel.x - capsule.theme.gap
                                                    : body.width - capsule.trailing) - page.x)
            height: Math.ceil(spoken.implicitHeight)
            clip: true
            visible: capsule.hasWords

            layer.enabled: capsule.overflowing
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: fade
                // Spread 1 about 0.5 maps the mask's alpha straight through, a ramp not a cut.
                maskThresholdMin: 0.5
                maskSpreadAtMin: 1
            }

            // Overflowing, the newest words stay in view and the oldest fade off the left.
            Text {
                id: spoken
                x: capsule.overflowing ? page.width - spoken.implicitWidth : 0
                text: capsule.spoke ? capsule.words(capsule.settled, capsule.tentative)
                                    : capsule.escaped(capsule.notice)
                textFormat: Text.StyledText
                wrapMode: Text.NoWrap
                maximumLineCount: 1
                font.pixelSize: capsule.spoke ? capsule.theme.textStrong : capsule.theme.textBody
                color: capsule.spoke ? capsule.theme.primaryText : capsule.theme.ember
            }
        }

        Item {
            id: fade
            width: page.width
            height: page.height
            visible: false
            layer.enabled: true

            Rectangle {
                width: capsule.theme.pillHeight * 1.5
                height: parent.height
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: "transparent" }
                    GradientStop { position: 1; color: "black" }
                }
            }
            Rectangle {
                x: capsule.theme.pillHeight * 1.5
                width: parent.width - x
                height: parent.height
                color: "black"
            }
        }

        Row {
            id: controls

            x: body.width - capsule.trailing - capsule.controlsRoom + capsule.theme.gapSnug
            anchors.verticalCenter: parent.verticalCenter
            spacing: capsule.theme.gapTight
            opacity: capsule.hearing ? 1 : 0
            visible: opacity > 0
            enabled: capsule.hearing
            Behavior on opacity {
                NumberAnimation { duration: capsule.theme.motionQuick }
            }

            IconButton {
                theme: capsule.theme
                source: "dialog-ok-apply"
                text: "Finish and paste"
                onClicked: capsule.finishWanted()
            }

            IconButton {
                theme: capsule.theme
                source: "window-close-symbolic"
                text: "Cancel"
                onClicked: capsule.cancelWanted()
            }
        }

        Text {
            id: timeLabel
            anchors.right: parent.right
            anchors.rightMargin: capsule.trailing + capsule.controlsRoom
            anchors.verticalCenter: parent.verticalCenter
            visible: capsule.clockShown
            text: capsule.clock(capsule.elapsed)
            font.pixelSize: capsule.theme.textBody
            font.features: { "tnum": 1 }
            color: capsule.theme.secondaryText
        }
    }
}
