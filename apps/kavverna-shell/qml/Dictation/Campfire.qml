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
    property bool sparking: false
    /// While the words are worked out the flame burns down to the embers on the hearth.
    property bool banked: false
    property real embers: fire.banked ? 1 : 0
    Behavior on embers {
        NumberAnimation { duration: fire.theme.motionCalm * 2; easing.type: Easing.InOutSine }
    }
    // Embers already in the air fade out with the rest rather than vanishing mid-flight.
    property real sparks: fire.sparking ? 1 : 0
    Behavior on sparks {
        NumberAnimation { duration: fire.theme.motionCalm }
    }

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
    readonly property real breadth: fire.width * (0.17 + 0.08 * fire.heat) * (1 - 0.3 * fire.embers)
    // Low and calm in silence, so a raised voice has room to lift it.
    readonly property real reach: fire.baseY * (0.42 + 0.5 * fire.heat) * fire.flicker
                                  * (1 - 0.5 * fire.embers)
    // Amplitudes rather than the clock follow the voice, so a change in level never jumps a phase.
    readonly property real sway: 0.35 + 0.75 * fire.heat

    // Repeatable noise from 0 to 1, so an ember's flight is drawn again the same at the same time.
    function noise(n) {
        const s = Math.sin(n * 12.9898 + 78.233) * 43758.5453
        return s - Math.floor(s)
    }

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
        opacity: (0.45 + 0.55 * fire.heat) * fire.flicker * (1 - 0.45 * fire.embers)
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
        readonly property real tipX: fire.baseX
            + tongue.half * 0.8 * fire.sway * fire.wave(tongue.t * 1.1, tongue.seed)
        readonly property real tipY: fire.baseY - tongue.tall
        readonly property real leftEdge: fire.baseX - tongue.half
        readonly property real rightEdge: fire.baseX + tongue.half
        readonly property real belly: fire.baseY - tongue.half
        // Both sides lean together and stay apart by a spread that never reaches zero: two
        // licks moving on their own crossed near the tip and pinched it off into a loose wisp.
        readonly property real lean: tongue.half * 0.5 * fire.sway * fire.wave(tongue.t * 1.5, tongue.seed + 3)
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
        half: fire.breadth * (0.4 + 0.12 * fire.heat)
        tall: fire.reach * (0.4 + 0.18 * fire.heat) * (1 + 0.08 * fire.wave(fire.time * 2.3, 11))
        seed: 9
        tipColour: fire.theme.fireCore
        baseColour: fire.theme.fireCore
        opacity: 0.55 + 0.45 * fire.heat
    }

    readonly property int emberSlots: 16

    Repeater {
        model: fire.sparks > 0 ? fire.emberSlots : 0

        Rectangle {
            id: ember

            required property int index

            readonly property real life: 0.9 + 0.12 * (ember.index % 3)
            readonly property real age: (fire.time + ember.index * ember.life / fire.emberSlots)
                                        / ember.life
            readonly property real cycle: Math.floor(ember.age) * fire.emberSlots + ember.index
            readonly property real u: ember.age - Math.floor(ember.age)
            // Read from the voice once, as the ember leaves: one in flight would blink or bob
            // with it.
            property real bornHeat: 0
            onCycleChanged: ember.bornHeat = fire.heat
            Component.onCompleted: ember.bornHeat = fire.heat
            // A few in silence, every slot alight with a raised voice.
            readonly property bool lit: fire.noise(ember.cycle + 0.5) < 0.15 + 0.85 * ember.bornHeat
            readonly property real fromX: fire.baseX + (fire.noise(ember.cycle + 1.5) - 0.5) * fire.width * 0.3
            // From where the tips reached when it left.
            readonly property real fromY: fire.baseY * (0.42 - 0.22 * ember.bornHeat
                                                        + 0.12 * fire.noise(ember.cycle + 2.5))
            readonly property real drift: (fire.noise(ember.cycle + 3.5) - 0.5) * 18
            // Hops up early in its life, higher for a louder voice but always inside the pill,
            // then falls past where it left.
            readonly property real fall: 12 + 12 * fire.noise(ember.cycle + 4.5)
            readonly property real thrown: 1 + 0.4 * ember.bornHeat
            readonly property real lift: 2 * ember.fall * ember.u * (ember.u - 0.5 * ember.thrown)

            width: fire.noise(ember.cycle + 5.5) < 0.5 ? 2 : 3
            height: ember.width
            radius: ember.width / 2
            x: ember.fromX + ember.drift * ember.u - ember.width / 2
            y: ember.fromY + ember.lift - ember.height / 2
            // The core's pale yellow vanishes on a light ground.
            color: ember.index % 2 && fire.theme.dark ? fire.theme.fireCore : fire.theme.fireEdge
            opacity: ember.lit ? fire.sparks * Math.min(1, ember.u * 8) * (1 - ember.u) : 0
        }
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
