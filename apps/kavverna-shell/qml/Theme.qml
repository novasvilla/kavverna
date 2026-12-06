import QtQuick
import org.kde.kirigami as Kirigami

/// Three caverns, each in two lights. The torch is the one Kavverna has always lived in:
/// charcoal and stone under a warm flame, parchment at the mouth. The tide is the same cave
/// flooded: deep blue-slate water with a cold bright accent. The ember is the cave burning
/// down: red heat on warmer darks, clay where the light reaches. Only the light or dark
/// question is asked of the desktop; every colour is Kavverna's own, so the panel looks like
/// itself on anybody's colour scheme.
///
/// Every text-on-surface pair was measured against WCAG AA before its values were frozen;
/// mutedText is decorative by design and sits below it in every palette, torch included.
QtObject {
    id: theme

    /// Unknown means nothing answered, which happens offscreen and in a bare session. A cave is
    /// dark until told otherwise.
    property bool dark: Application.styleHints.colorScheme !== Qt.Light

    /// Which palette dresses the panel. A name nobody knows falls back to the torch, so a
    /// hand-edited settings file cannot leave the panel unreadable.
    property string name: "torch"

    readonly property var palettes: ({
        torch: {
            dark: {
                // Torchlight, and the one colour that stays whatever the desktop says.
                accent: "#E9B44C",
                ember: "#E9573D",
                surface: Qt.rgba(0.102, 0.094, 0.086, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.06),
                sunken: Qt.rgba(1, 1, 1, 0.05),
                hairline: Qt.rgba(1, 1, 1, 0.09),
                control: Qt.rgba(1, 1, 1, 0.08),
                controlDown: Qt.rgba(1, 1, 1, 0.16),
                primaryText: Qt.rgba(1, 1, 1, 0.95),
                secondaryText: Qt.rgba(1, 1, 1, 0.52),
                mutedText: Qt.rgba(1, 1, 1, 0.25),
                cavemanSkin: "#B07A52",
                cavemanHide: "#563722",
                cavemanStone: "#4A423A",
                cavemanMouth: "#24160E"
            },
            light: {
                // Burnt down on parchment: the bright flame reads at 3.4 to 1 there, below
                // what text needs. Ink on parchment starts from a bright ground, so every
                // tint needs more separation than charcoal asked for.
                accent: "#94600F",
                ember: "#B33923",
                surface: Qt.rgba(0.925, 0.894, 0.843, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.72),
                sunken: Qt.rgba(0.30, 0.24, 0.15, 0.11),
                hairline: Qt.rgba(0.30, 0.24, 0.15, 0.24),
                control: Qt.rgba(0.30, 0.24, 0.15, 0.15),
                controlDown: Qt.rgba(0.30, 0.24, 0.15, 0.28),
                primaryText: Qt.rgba(0.13, 0.10, 0.07, 0.95),
                secondaryText: Qt.rgba(0.11, 0.09, 0.06, 0.72),
                mutedText: Qt.rgba(0.11, 0.09, 0.06, 0.50),
                cavemanSkin: "#9A6440",
                cavemanHide: "#5A3A24",
                cavemanStone: "#9C8F7C",
                cavemanMouth: "#24160E"
            }
        },
        tide: {
            dark: {
                // Deep water: blue-slate ground, moonlit blue accent, rose for the top of
                // the ladder, and text the colour of foam rather than plain white.
                accent: "#7AA2F7",
                ember: "#F7768E",
                surface: Qt.rgba(0.102, 0.106, 0.149, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.06),
                sunken: Qt.rgba(1, 1, 1, 0.05),
                hairline: Qt.rgba(1, 1, 1, 0.09),
                control: Qt.rgba(1, 1, 1, 0.08),
                controlDown: Qt.rgba(1, 1, 1, 0.16),
                primaryText: "#C0CAF5",
                secondaryText: Qt.alpha("#C0CAF5", 0.66),
                mutedText: Qt.alpha("#C0CAF5", 0.34),
                cavemanSkin: "#A08890",
                cavemanHide: "#3E4566",
                cavemanStone: "#3A3F55",
                cavemanMouth: "#12131B"
            },
            light: {
                // The same water in daylight: cool grey ground, the accent deepened until it
                // reads as text, ink mixed from slate rather than from brown.
                accent: "#2E5FC7",
                ember: "#B02A47",
                surface: Qt.rgba(0.882, 0.886, 0.906, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.72),
                sunken: Qt.rgba(0.14, 0.16, 0.23, 0.11),
                hairline: Qt.rgba(0.14, 0.16, 0.23, 0.24),
                control: Qt.rgba(0.14, 0.16, 0.23, 0.15),
                controlDown: Qt.rgba(0.14, 0.16, 0.23, 0.28),
                primaryText: Qt.alpha("#24283B", 0.95),
                secondaryText: Qt.alpha("#24283B", 0.75),
                mutedText: Qt.alpha("#24283B", 0.52),
                cavemanSkin: "#8E6E6A",
                cavemanHide: "#3E4766",
                cavemanStone: "#9298AA",
                cavemanMouth: "#1A1C28"
            }
        },
        ember: {
            dark: {
                // The fire itself: red-orange flame on charcoal warmed through, whites with
                // the chill taken off, and the torch's amber demoted to the warning rung.
                accent: "#EF6D50",
                ember: "#E9B44C",
                surface: Qt.rgba(0.114, 0.090, 0.082, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.06),
                sunken: Qt.rgba(1, 1, 1, 0.05),
                hairline: Qt.rgba(1, 1, 1, 0.09),
                control: Qt.rgba(1, 1, 1, 0.08),
                controlDown: Qt.rgba(1, 1, 1, 0.16),
                primaryText: Qt.rgba(1.0, 0.97, 0.95, 0.95),
                secondaryText: Qt.rgba(1.0, 0.95, 0.92, 0.54),
                mutedText: Qt.rgba(1.0, 0.95, 0.92, 0.27),
                cavemanSkin: "#B8735A",
                cavemanHide: "#5A2A1E",
                cavemanStone: "#4E3A34",
                cavemanMouth: "#22100C"
            },
            light: {
                // Fired clay: terracotta ground, the red deepened to brick so it carries
                // text, and dark amber where heat needs naming.
                accent: "#9C2F1E",
                ember: "#8A5A00",
                surface: Qt.rgba(0.933, 0.871, 0.831, 0.97),
                raised: Qt.rgba(1, 1, 1, 0.72),
                sunken: Qt.rgba(0.32, 0.20, 0.15, 0.11),
                hairline: Qt.rgba(0.32, 0.20, 0.15, 0.24),
                control: Qt.rgba(0.32, 0.20, 0.15, 0.15),
                controlDown: Qt.rgba(0.32, 0.20, 0.15, 0.28),
                primaryText: Qt.rgba(0.15, 0.09, 0.07, 0.95),
                secondaryText: Qt.rgba(0.13, 0.08, 0.06, 0.72),
                mutedText: Qt.rgba(0.13, 0.08, 0.06, 0.50),
                cavemanSkin: "#A0583E",
                cavemanHide: "#5E2A1E",
                cavemanStone: "#9E8676",
                cavemanMouth: "#22100C"
            }
        }
    })

    readonly property var shade: (palettes[name] ?? palettes.torch)[dark ? "dark" : "light"]

    readonly property color accent: shade.accent
    /// The middle of the ladder: a reading worth noticing, and the mark of a hold in place.
    readonly property color warm: accent
    /// The top of it. Load or heat past the point where noticing is enough.
    readonly property color ember: shade.ember

    /// The logo's mark, top to bottom. The torch is Kavverna's own cave, so there the mark keeps
    /// Ian Ponce Vargas's gradient exactly as he drew it, in light and dark alike: his colours
    /// are never retuned to suit a background. Any other palette has a light of its own, and his
    /// orange beside a blue or red accent would fight it, so there the mark steps back to the
    /// text colour rather than borrowing the accent. It stays lit whether or not a hold is in
    /// place; saying that is the pill's job.
    readonly property bool designersColours: name === "torch" || palettes[name] === undefined
    readonly property color markTop: designersColours ? "#ffab03" : primaryText
    readonly property color markBottom: designersColours ? "#fff612" : primaryText

    readonly property color surface: shade.surface
    readonly property color raised: shade.raised
    readonly property color sunken: shade.sunken
    readonly property color hairline: shade.hairline
    readonly property color control: shade.control
    readonly property color controlDown: shade.controlDown
    readonly property color selected: Qt.alpha(accent, dark ? 0.26 : 0.22)
    /// The fainter wash behind something running, a step below a selection.
    readonly property color glow: Qt.alpha(accent, 0.18)
    /// The same wash in ember, behind something that is one press away from losing data.
    readonly property color emberGlow: Qt.alpha(ember, 0.18)
    /// The campfire in the dictation pill: the mark as its hearth and a flame rising from it.
    /// The torch burns in the designer's two colours; any other palette burns in its own accent
    /// with its ember at the root.
    readonly property color fireEdge: designersColours ? "#ffab03" : accent
    readonly property color fireCore: designersColours ? "#fff612" : Qt.lighter(accent, dark ? 1.3 : 1.6)
    readonly property color fireBase: designersColours ? "#ffab03" : ember
    /// The designer's amber and yellow all but vanish on light parchment (1.5:1 and 1.1:1), so
    /// on light Torch the hearth gets a dark amber hairline. Nothing anywhere else.
    readonly property color fireRim: designersColours && !dark ? "#8a5300" : "transparent"
    /// The caveman by the campfire: skin, the fur he wears as hair, beard and tunic, the stone he
    /// sits on, and the inside of his mouth. The fire lights his near side on top of these.
    readonly property color cavemanSkin: shade.cavemanSkin
    readonly property color cavemanHide: shade.cavemanHide
    readonly property color cavemanStone: shade.cavemanStone
    readonly property color cavemanMouth: shade.cavemanMouth
    /// The light the campfire throws round itself: a flame rather than a wash, so it is several
    /// times brighter than the glow.
    readonly property color torchlight: Qt.alpha(fireEdge, dark ? 0.55 : 0.42)
    /// The same flame's light where it falls across the dictation pill, faint enough that the
    /// words over it keep their contrast.
    readonly property color firelight: Qt.alpha(fireEdge, dark ? 0.20 : 0.16)
    /// Dims the desktop behind a centred overlay.
    readonly property color scrim: Qt.rgba(0, 0, 0, dark ? 0.5 : 0.32)
    /// The dictation pill floats over somebody else's window: the panel's own ground, a shade
    /// deeper in the dark so it reads as a cave mouth against any window.
    readonly property color pillGround: dark ? Qt.darker(surface, 1.3) : surface
    readonly property color pillShadow: Qt.rgba(0, 0, 0, dark ? 0.55 : 0.22)

    readonly property color primaryText: shade.primaryText
    readonly property color secondaryText: shade.secondaryText
    readonly property color mutedText: shade.mutedText

    /// Where the keyboard is. Drawn only for keyboard focus, never after a click.
    readonly property color focusRing: accent
    readonly property int focusWidth: 2

    // Only what is genuinely repeated. A one-off pixel value doing a local job, the seven pixel
    // dot or the one pixel gap between a title and its detail, is geometry rather than scale and
    // stays where it is used.
    readonly property int gapTight: 4
    readonly property int gapSnug: 6
    readonly property int gap: 10
    /// What a card holds itself away from its own edge, and what one card keeps from the next.
    readonly property int pad: 12

    readonly property int radiusSmall: 6
    /// A row in a list and a tab in the strip: rounder than a button, tighter than a card.
    readonly property int radiusRow: 8
    readonly property int radius: 10
    /// The outer skin of a window, the panel's and the shelf's, and the ghosts that stand in
    /// for them during a drag.
    readonly property int radiusSurface: 14

    readonly property int buttonHeight: 26
    /// For buttons that sit inside a row of a list, or a row of several presets.
    readonly property int buttonHeightCompact: 22

    /// The clipboard list scrolls inside a height of its own rather than growing the page, so
    /// the search above it and the counts below it stay where they are.
    readonly property int clipboardListHeight: 284
    readonly property int clipboardEmptyHeight: 72
    /// A copied picture in its row: always this tall, never wider than this, aspect kept.
    readonly property int thumbnailHeight: 40
    readonly property int thumbnailWidth: 64

    /// A border that only outlines, a field's focus edge or a swatch's rim.
    readonly property int hairlineWidth: 1
    /// The strip under a row that shows a download's progress.
    readonly property int progressHeight: 2
    /// The space above and below a badge's word.
    readonly property int badgeInset: 1

    /// The dictation pill: a capsule of constant height that widens only as far as its words.
    readonly property int pillHeight: 44
    readonly property int pillRadius: pillHeight / 2
    readonly property int pillMaxWidth: 560
    /// Transparent room around the capsule inside its window, for the shadow and the rise in.
    readonly property int pillRoom: 24

    readonly property int iconSmall: 12
    readonly property int iconMedium: 16
    readonly property int iconLarge: 18

    /// How far a fold under a meter sits in: past the chevron, so its rows line up with the
    /// meter's label rather than with the chevron that opened them.
    readonly property int foldIndent: iconSmall + gapSnug
    /// A row for something that has already gone, an application that exited or a port an
    /// action closed, kept until the next reading drops it.
    readonly property real gone: 0.45

    // Durations come from the desktop, which scales them by Plasma's animation speed and makes
    // them zero when animations are switched off, so motion here obeys the same setting as
    // everything else on the screen.
    /// A control answering a press, an action appearing on hover.
    readonly property int motionQuick: Kirigami.Units.shortDuration
    /// A page or a group of settings arriving.
    readonly property int motionCalm: Kirigami.Units.longDuration
    /// Something floating arriving, and leaving a little faster than it came.
    readonly property int motionEnter: Math.round(motionCalm * 0.9)
    readonly property int motionExit: Math.round(motionCalm * 0.7)

    readonly property int textFine: 9
    readonly property int textSmall: 10
    readonly property int textBody: 11
    readonly property int textStrong: 13
    readonly property int textTitle: 16
}
