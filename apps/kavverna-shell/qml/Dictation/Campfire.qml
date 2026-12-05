import QtQuick
import QtQuick.Shapes
import "../Shared"

/// Kavverna's mark as a hearth with a flame in two tongues licking from its top, rising with
/// the voice, all in the theme's fire. Its light is drawn behind it here; the light on the pill
/// is the pill's.
Item {
    id: fire

    required property var theme
    /// Seconds on the pill's clock. Every wobble is a function of it, so a still clock is a
    /// still flame.
    property real time: 0
    /// 0 to 1, already smoothed.
    property real heat: 0
    /// Near 1, the shared flicker the pill's firelight also follows.
    property real flicker: 1
    property bool dim: false

    implicitWidth: 26
    implicitHeight: 40

    // Sines with incommensurate periods never line up into a visible loop.
    function wave(t, seed) {
        return 0.5 * Math.sin(t * 1.9 + seed) + 0.3 * Math.sin(t * 3.7 + seed * 1.7)
             + 0.2 * Math.sin(t * 7.3 + seed * 2.3)
    }

    readonly property real hearthHeight: fire.width * hearth.proportion
    readonly property real hearthY: fire.height - fire.hearthHeight
    readonly property real baseX: fire.width / 2
    // Halfway down the mark's top bar, which hides the round foot of every tongue.
    readonly property real baseY: fire.hearthY + fire.hearthHeight * 0.153
    readonly property real breadth: fire.width * (0.20 + 0.04 * fire.heat)
    readonly property real reach: fire.baseY * (0.62 + 0.33 * fire.heat) * fire.flicker

    opacity: fire.dim ? fire.theme.gone : 1
    Behavior on opacity {
        NumberAnimation { duration: fire.theme.motionCalm }
    }

    Shape {
        id: glow

        readonly property real size: fire.height * 1.5

        x: fire.baseX - glow.size / 2
        y: fire.baseY - glow.size * 0.62
        width: glow.size
        height: glow.size
        opacity: (0.45 + 0.55 * fire.heat) * fire.flicker
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: RadialGradient {
                centerX: glow.size / 2
                centerY: glow.size / 2
                centerRadius: glow.size / 2
                focalX: glow.size / 2
                focalY: glow.size / 2
                GradientStop { position: 0; color: fire.theme.torchlight }
                GradientStop { position: 0.5; color: Qt.alpha(fire.theme.torchlight, 0.18) }
                GradientStop { position: 1; color: Qt.alpha(fire.theme.torchlight, 0) }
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

        readonly property real t: fire.time
        readonly property real tipX: fire.baseX + tongue.half * 0.8 * fire.wave(tongue.t * 1.1, tongue.seed)
        readonly property real tipY: fire.baseY - tongue.tall
        readonly property real leftEdge: fire.baseX - tongue.half
        readonly property real rightEdge: fire.baseX + tongue.half
        readonly property real belly: fire.baseY - tongue.half
        // Both sides lean together and stay apart by a spread that never reaches zero: two
        // licks moving on their own crossed near the tip and pinched it off into a loose wisp.
        readonly property real lean: tongue.half * 0.5 * fire.wave(tongue.t * 1.5, tongue.seed + 3)
        readonly property real spread: tongue.half * (0.3 + 0.12 * fire.wave(tongue.t * 1.3, tongue.seed + 5))

        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: LinearGradient {
                x1: 0; y1: tongue.tipY
                x2: 0; y2: fire.baseY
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
                control1Y: fire.baseY + tongue.half * 0.33
                control2X: tongue.leftEdge
                control2Y: fire.baseY + tongue.half * 0.33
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
        half: fire.breadth
        tall: fire.reach
        seed: 0
        tipColour: fire.theme.fireEdge
        baseColour: fire.theme.fireBase
        opacity: 0.85
    }

    Tongue {
        half: fire.breadth * 0.74
        tall: fire.reach * 0.78 * (1 + 0.06 * fire.wave(fire.time * 1.7, 4))
        seed: 4
        tipColour: fire.theme.fireEdge
        baseColour: fire.theme.fireCore
    }

    Tongue {
        half: fire.breadth * 0.45
        tall: fire.reach * 0.48 * (1 + 0.08 * fire.wave(fire.time * 2.3, 11))
        seed: 9
        tipColour: fire.theme.fireCore
        baseColour: fire.theme.fireCore
    }

    Mark {
        id: hearth
        y: fire.hearthY
        width: fire.width
        height: fire.hearthHeight
        theme: fire.theme
        topColour: fire.theme.fireEdge
        bottomColour: fire.theme.fireCore
        rimColour: fire.theme.fireRim
    }
}
