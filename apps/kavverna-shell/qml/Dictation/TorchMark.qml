import QtQuick
import QtQuick.Shapes
import "../Shared"

/// The mark as a torch: its light follows the voice while listening and flickers while the
/// words are worked out.
Item {
    id: torch

    required property var theme
    property real level: 0
    property bool listening: false
    property bool thinking: false
    property bool silent: false

    // Microphone RMS mapped from -50 dB (nothing) to -10 dB (a raised voice), since the raw
    // amplitude of ordinary speech sits in the bottom tenth of its range.
    readonly property real loudness: {
        const decibels = 20 * Math.log10(Math.max(torch.level, 0.000001))
        return Math.min(1, Math.max(0, (decibels + 50) / 40))
    }

    property real flicker: 0.6

    property real heat: torch.silent ? 0
        : torch.listening ? torch.loudness
        : torch.thinking ? torch.flicker
        : 0.25
    Behavior on heat {
        NumberAnimation { duration: torch.theme.motionCalm; easing.type: Easing.OutCubic }
    }

    implicitWidth: 28
    implicitHeight: 28

    // A zero duration means the desktop has animations off, and an infinite loop of zero-length
    // steps would spin.
    SequentialAnimation {
        running: torch.thinking && !torch.silent && torch.theme.motionCalm > 0
        loops: Animation.Infinite

        NumberAnimation {
            target: torch; property: "flicker"; to: 0.85
            duration: torch.theme.motionCalm; easing.type: Easing.InOutSine
        }
        NumberAnimation {
            target: torch; property: "flicker"; to: 0.5
            duration: Math.round(torch.theme.motionCalm * 0.7); easing.type: Easing.InOutSine
        }
        NumberAnimation {
            target: torch; property: "flicker"; to: 0.75
            duration: Math.round(torch.theme.motionCalm * 0.5); easing.type: Easing.InOutSine
        }
        NumberAnimation {
            target: torch; property: "flicker"; to: 0.55
            duration: Math.round(torch.theme.motionCalm * 1.2); easing.type: Easing.InOutSine
        }
    }

    Shape {
        id: light

        readonly property real reach: torch.width * 0.8

        anchors.centerIn: parent
        width: reach * 2
        height: reach * 2
        scale: 0.55 + 0.45 * torch.heat
        opacity: 0.2 + 0.8 * torch.heat
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: RadialGradient {
                centerX: light.reach
                centerY: light.reach
                centerRadius: light.reach
                focalX: light.reach
                focalY: light.reach
                GradientStop { position: 0; color: torch.theme.torchlight }
                GradientStop { position: 0.45; color: Qt.alpha(torch.theme.torchlight, 0.35) }
                GradientStop { position: 1; color: Qt.alpha(torch.theme.torchlight, 0) }
            }

            PathAngleArc {
                centerX: light.reach
                centerY: light.reach
                radiusX: light.reach
                radiusY: light.reach
                startAngle: 0
                sweepAngle: 360
            }
        }
    }

    Mark {
        anchors.fill: parent
        theme: torch.theme
        opacity: torch.silent ? torch.theme.gone : 1

        Behavior on opacity {
            NumberAnimation { duration: torch.theme.motionQuick }
        }
    }
}
