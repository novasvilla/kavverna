import QtQuick
import QtQuick.Shapes

/// Kavverna's mark in the theme's gradient. Drawn as a path because Kirigami.Icon tints only
/// icons it finds by name in the theme: an SVG it is handed by path keeps its own black
/// whatever `isMask` says, which was checked.
Item {
    id: mark

    required property var theme
    property color topColour: mark.theme.markTop
    property color bottomColour: mark.theme.markBottom
    property color rimColour: "transparent"
    /// Height over width of the drawn mark, for a holder that sizes it to fit.
    readonly property real proportion: outline.height / outline.width

    implicitWidth: 38
    implicitHeight: 38

    Shape {
        id: outline
        anchors.centerIn: parent
        // The path's own bounds, from the logo's 512 square.
        width: 373.008
        height: 248.664
        scale: parent.width / width
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            // One device pixel whatever the mark is scaled to.
            strokeWidth: mark.rimColour.a > 0 ? 1 / outline.scale : -1
            strokeColor: mark.rimColour
            fillGradient: LinearGradient {
                x1: 0
                y1: 0
                x2: 0
                y2: 248.664
                GradientStop { position: 0; color: mark.topColour }
                GradientStop { position: 1; color: mark.bottomColour }
            }

            PathSvg {
                path: "m 38.00068,0 c -20.902102,0 -38.000679,17.10028 -38.000679,38.00238 0,20.90209 17.098579,38.00068 38.000679,38.00068 h 87.90061 L 16.404664,185.4963 c -14.399326,14.39933 -14.399326,37.96862 0,52.36794 14.399625,14.39963 37.970035,14.39965 52.369645,0 l 118.20958,-118.20786 117.2513,117.253 c 14.39903,14.399 37.96723,14.39901 52.36625,0 7.19951,-7.19952 10.87289,-16.72009 10.87289,-26.18482 0,-9.46473 -3.67337,-18.98532 -10.87289,-26.18483 L 248.064799,76.00306 h 86.94233 c 20.9021,0 38.00067,-17.09859 38.00067,-38.00068 0,-20.9021 -17.09856,-38.00238 -38.00067,-38.00238 z"
            }
        }
    }
}
