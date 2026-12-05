import QtQuick
import QtQuick.Shapes

/// A flame in two tongues, ember round a yellow core, licking on its own and rising with the
/// voice. Its light is drawn behind it here; the light on the pill is the pill's.
Item {
    id: torch

    required property var theme
    /// Seconds on the pill's clock. Every wobble is a function of it, so a still clock is a
    /// still flame.
    property real time: 0
    /// 0 to 1, already smoothed.
    property real heat: 0
    /// Near 1, the shared flicker the pill's firelight also follows.
    property real flicker: 1
    property bool dim: false

    implicitWidth: 22
    implicitHeight: 36

    // Sines with incommensurate periods never line up into a visible loop.
    function wave(t, seed) {
        return 0.5 * Math.sin(t * 1.9 + seed) + 0.3 * Math.sin(t * 3.7 + seed * 1.7)
             + 0.2 * Math.sin(t * 7.3 + seed * 2.3)
    }

    readonly property real baseX: torch.width / 2
    readonly property real baseY: Math.round(torch.height * 0.8)
    readonly property real breadth: torch.width * (0.26 + 0.05 * torch.heat)
    readonly property real reach: torch.height * (0.50 + 0.30 * torch.heat) * torch.flicker

    opacity: torch.dim ? torch.theme.gone : 1
    Behavior on opacity {
        NumberAnimation { duration: torch.theme.motionCalm }
    }

    Shape {
        id: glow

        readonly property real size: torch.height * 1.5

        x: torch.baseX - glow.size / 2
        y: torch.baseY - glow.size * 0.62
        width: glow.size
        height: glow.size
        opacity: (0.45 + 0.55 * torch.heat) * torch.flicker
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: RadialGradient {
                centerX: glow.size / 2
                centerY: glow.size / 2
                centerRadius: glow.size / 2
                focalX: glow.size / 2
                focalY: glow.size / 2
                GradientStop { position: 0; color: torch.theme.torchlight }
                GradientStop { position: 0.5; color: Qt.alpha(torch.theme.torchlight, 0.18) }
                GradientStop { position: 1; color: Qt.alpha(torch.theme.torchlight, 0) }
            }

            PathAngleArc {
                centerX: glow.size / 2
                centerY: glow.size / 2
                radiusX: glow.size / 2
                radiusY: glow.size / 2
                startAngle: 0
                sweepAngle: 360
            }
        }
    }

    component Tongue: Shape {
        id: tongue

        required property real half
        required property real tall
        required property real seed
        property color tipColour
        property color baseColour

        readonly property real t: torch.time
        readonly property real tipX: torch.baseX + tongue.half * 0.8 * torch.wave(tongue.t * 1.1, tongue.seed)
        readonly property real tipY: torch.baseY - tongue.tall
        readonly property real leftEdge: torch.baseX - tongue.half
        readonly property real rightEdge: torch.baseX + tongue.half
        readonly property real belly: torch.baseY - tongue.half
        // Both sides lean together and stay apart by a spread that never reaches zero: two
        // licks moving on their own crossed near the tip and pinched it off into a loose wisp.
        readonly property real lean: tongue.half * 0.5 * torch.wave(tongue.t * 1.5, tongue.seed + 3)
        readonly property real spread: tongue.half * (0.3 + 0.12 * torch.wave(tongue.t * 1.3, tongue.seed + 5))

        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: LinearGradient {
                x1: 0; y1: tongue.tipY
                x2: 0; y2: torch.baseY
                GradientStop { position: 0; color: Qt.alpha(tongue.tipColour, 0.0) }
                GradientStop { position: 0.22; color: tongue.tipColour }
                GradientStop { position: 1; color: tongue.baseColour }
            }

            startX: tongue.tipX
            startY: tongue.tipY

            PathCubic {
                control1X: tongue.tipX + tongue.spread + tongue.lean
                control1Y: tongue.tipY + tongue.tall * 0.42
                control2X: tongue.rightEdge + tongue.lean * 0.4
                control2Y: tongue.belly - tongue.tall * 0.28
                x: tongue.rightEdge
                y: tongue.belly
            }
            // A cubic with its handles a third of the radius past the base reads as a half circle.
            PathCubic {
                control1X: tongue.rightEdge
                control1Y: torch.baseY + tongue.half * 0.33
                control2X: tongue.leftEdge
                control2Y: torch.baseY + tongue.half * 0.33
                x: tongue.leftEdge
                y: tongue.belly
            }
            PathCubic {
                control1X: tongue.leftEdge + tongue.lean * 0.4
                control1Y: tongue.belly - tongue.tall * 0.28
                control2X: tongue.tipX - tongue.spread + tongue.lean
                control2Y: tongue.tipY + tongue.tall * 0.42
                x: tongue.tipX
                y: tongue.tipY
            }
        }
    }

    Tongue {
        half: torch.breadth
        tall: torch.reach
        seed: 0
        tipColour: torch.theme.ember
        baseColour: torch.theme.ember
        opacity: 0.85
    }

    Tongue {
        half: torch.breadth * 0.74
        tall: torch.reach * 0.78 * (1 + 0.06 * torch.wave(torch.time * 1.7, 4))
        seed: 4
        tipColour: torch.theme.ember
        baseColour: torch.theme.markTop
    }

    Tongue {
        half: torch.breadth * 0.45
        tall: torch.reach * 0.48 * (1 + 0.08 * torch.wave(torch.time * 2.3, 11))
        seed: 9
        tipColour: torch.theme.markTop
        baseColour: torch.theme.markBottom
    }
}
