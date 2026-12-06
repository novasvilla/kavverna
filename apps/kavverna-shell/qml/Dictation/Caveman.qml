import QtQuick
import QtQuick.Shapes

/// A caveman sitting on a stone and telling the fire what to write. Drawn in profile facing the
/// fire on his right, flat like the mark, with the side towards the flames lit by them.
Item {
    id: caveman

    required property var theme
    /// Seconds on the pill's clock.
    property real time: 0
    /// 0 to 1, already smoothed: how far his jaw drops.
    property real voice: 0
    /// 0 to 1, the fire's heat, which decides how much of him it lights.
    property real heat: 0
    /// Sat back from the fire while the words are worked out.
    property bool resting: false

    property real back: caveman.resting ? 1 : 0
    Behavior on back {
        NumberAnimation { duration: caveman.theme.motionCalm * 2; easing.type: Easing.InOutSine }
    }

    // His drawing is 24 by 36, the stone's foot on its bottom edge.
    readonly property real units: caveman.width / 24
    readonly property real breath: Math.sin(caveman.time * 1.7)
    readonly property real lit: 0.15 + 0.3 * caveman.heat

    implicitWidth: 22
    implicitHeight: 33

    function firelit(colour) {
        return Qt.tint(colour, Qt.alpha(caveman.theme.fireEdge, caveman.lit))
    }

    component Part: Shape {
        id: part

        required property color colour
        property alias path: outline.path

        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeWidth: -1
            fillGradient: LinearGradient {
                x1: 4; y1: 0
                x2: 22; y2: 0
                GradientStop { position: 0; color: part.colour }
                GradientStop { position: 1; color: caveman.firelit(part.colour) }
            }

            PathSvg { id: outline }
        }
    }

    Item {
        id: drawing

        width: 24
        height: 36
        scale: caveman.units
        transformOrigin: Item.TopLeft

        Part {
            colour: caveman.theme.cavemanStone
            path: "M 2 36 C 2 32.2 4.8 30.6 8.5 30.6 C 12.2 30.6 15 32.2 15 36 Z"
        }

        // Leaning towards the fire from the hips, and further back while he waits.
        Item {
            id: body

            anchors.fill: parent
            transform: Rotation {
                origin.x: 7
                origin.y: 32
                angle: 5 - 11 * caveman.back
            }

            Part {
                colour: caveman.theme.cavemanSkin
                path: "M 6 30 C 9 27.4 14 26 17.6 26.4 C 19.2 26.7 19.8 28 19.4 29.5 L 18.9 34.8 L 20.6 35.1 C 21.3 35.3 21.3 36 20.6 36 L 16.8 36 L 17 30.2 C 13.6 30.6 10 32 7 32.6 Z"
            }

            Item {
                anchors.fill: parent
                transform: Translate { y: -0.35 * caveman.breath }

                Part {
                    colour: caveman.theme.cavemanHide
                    path: "M 4 32 C 2.5 27 3.5 20 8 16.5 C 10 15.2 12.5 15 14 16 C 16.5 18 17 23 15.5 28 L 14 29.5 L 13 28.3 L 11.6 30 L 10.4 28.6 L 9 30.4 L 7.6 29 L 6 31 Z"
                }

                // Warming his hands, and drawn forward a little as he speaks.
                Part {
                    colour: caveman.theme.cavemanSkin
                    path: "M 10 17.5 C 13 18 17 20 20.5 21 C 22 21.4 22.6 22.6 21.8 23.6 C 21 24.4 19.6 24 18.8 23.6 C 15.5 22.6 12 21.8 9.5 21 Z"
                    transform: Rotation {
                        origin.x: 10.5
                        origin.y: 19
                        angle: -6 * caveman.voice * (1 - caveman.back)
                    }
                }

                Item {
                    id: head

                    anchors.fill: parent
                    transform: [
                        Rotation {
                            origin.x: 12
                            origin.y: 15
                            // Lifted as he speaks, bowed a little as he breathes.
                            angle: -5 * caveman.voice + 1.2 * caveman.breath
                        },
                        Translate { y: -0.25 * caveman.breath }
                    ]

                    Part {
                        colour: caveman.theme.cavemanMouth
                        path: "M 13 12.4 L 19.2 12.2 L 19.4 15.2 L 13 15.4 Z"
                    }

                    Part {
                        colour: caveman.theme.cavemanSkin
                        path: "M 8.5 9 C 8.5 5.5 11 3.8 13.8 3.8 C 16.8 3.8 18.6 6 18.8 8.6 L 20.4 11 C 20.6 11.5 20.2 11.9 19.6 11.9 L 18.9 12.1 L 18.9 12.9 L 14 15.5 C 11 15.5 8.5 12.8 8.5 9 Z"
                    }

                    Part {
                        colour: caveman.theme.cavemanHide
                        path: "M 7.5 10.5 C 5.6 9.6 5.8 7.4 7 6.6 C 6.4 4.6 7.8 2.8 9.6 2.8 C 10.4 1.2 12.6 0.6 14.2 1.4 C 15.8 0.8 17.8 1.8 18.4 3.4 C 19.6 4.2 19.8 5.8 19.2 6.8 C 18 6 16.6 5.6 15.2 6 C 13.5 6.4 12.6 7.6 11.8 9 C 11 10.4 10.6 12.6 10.8 14 C 9.2 13.6 7.6 12.4 7.5 10.5 Z"
                    }

                    Rectangle {
                        x: 16.1
                        y: 7.9
                        width: 1.4
                        height: 1.4
                        radius: 0.7
                        color: caveman.theme.cavemanMouth
                    }

                    // The beard is his jaw: it drops open on the hinge below his ear.
                    Part {
                        colour: caveman.theme.cavemanHide
                        path: "M 18.9 12.9 C 19.6 14.6 19.4 16.6 18.2 17.8 C 17.8 19 16.4 19.8 15.2 19.4 C 14.2 20.2 12.6 19.8 12 18.8 C 10.8 18.6 10.2 17.2 10.6 16 C 10.2 15 10.5 13.8 11.2 13 C 13 13.6 16.2 13.6 18.9 12.9 Z"
                        transform: Rotation {
                            origin.x: 12.2
                            origin.y: 13
                            angle: 40 * Math.min(1, caveman.voice * 2)
                        }
                    }
                }
            }
        }
    }
}
