import QtQuick

/// Five bars that rise with the voice, and settle into a slow travelling shimmer while the
/// words are worked out.
Item {
    id: meter

    required property var theme
    property real time: 0
    /// 0 to 1, already smoothed.
    property real heat: 0
    property bool thinking: false

    readonly property int bars: 5
    readonly property int bar: 3
    readonly property int spacing: 3
    readonly property int lowest: 4
    readonly property int highest: 20

    // Blends voice into shimmer rather than snapping between them.
    property real calm: meter.thinking ? 1 : 0
    Behavior on calm {
        NumberAnimation { duration: meter.theme.motionCalm * 2; easing.type: Easing.InOutSine }
    }

    implicitWidth: meter.bars * meter.bar + (meter.bars - 1) * meter.spacing
    implicitHeight: meter.highest

    Repeater {
        model: meter.bars

        Rectangle {
            required property int index

            // The middle bar answers the voice most, the outer ones least.
            readonly property real shape: [0.55, 0.85, 1, 0.75, 0.5][index]
            readonly property real voice: Math.min(1, meter.heat * shape
                * (0.78 + 0.22 * Math.sin(meter.time * (6.1 + index * 1.3) + index * 2.1)))
            readonly property real shimmer: 0.5 + 0.5 * Math.sin(meter.time * 4.2 - index * 0.9)
            readonly property real amount: voice * (1 - meter.calm) + 0.35 * shimmer * meter.calm

            x: index * (meter.bar + meter.spacing)
            width: meter.bar
            height: Math.round(meter.lowest + (meter.highest - meter.lowest) * amount)
            anchors.verticalCenter: parent.verticalCenter
            radius: meter.bar / 2
            color: meter.theme.accent
            opacity: 0.45 + 0.55 * Math.max(amount, meter.calm * shimmer)
        }
    }
}
