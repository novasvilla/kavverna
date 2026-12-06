import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.layershell as LayerShell
import org.kde.kirigami as Kirigami
import dev.kavverna.shell
import "MenuPanel"
import "Shared"
import "Settings"
import "Shelf"
import "Dictation"
import "Guide"

Window {
    id: root

    readonly property int energyPage: 0
    readonly property int soundPage: 1
    readonly property int monitoringPage: 2
    readonly property int clipboardPage: 3
    readonly property int toolsPage: 4
    property int page: hub.page
    property bool panelHadFocus: false
    /// The theme by a name a delegate can reach. Inside a delegate that has a `theme` property
    /// of its own, a bare `theme` is that property, not the object below, so `theme: theme`
    /// there binds the property to itself and every colour reads as undefined.
    readonly property var panelTheme: theme

    /// A footer link: an icon from the desktop theme and the word for what it does.
    component FooterAction: Pressable {
        id: footerLink

        required property string source

        padding: footerLink.theme.gapTight
        fill: footerLink.down ? footerLink.theme.controlDown
            : footerLink.hovered ? footerLink.theme.control : "transparent"

        contentItem: RowLayout {
            spacing: footerLink.theme.gapSnug

            Kirigami.Icon {
                source: footerLink.source
                implicitWidth: footerLink.theme.iconMedium
                implicitHeight: footerLink.theme.iconMedium
                isMask: true
                color: footerLink.theme.secondaryText
            }

            Label {
                text: footerLink.text
                font.pixelSize: footerLink.theme.textBody
                color: footerLink.theme.secondaryText
            }
        }
    }

    /// True while the utility is in the features list. Reading `features.installed` here is what
    /// makes every binding below re-evaluate the moment one is switched off.
    function shows(id) {
        const at = features.ids.indexOf(id)
        return at >= 0 && features.installed[at]
    }

    /// Installed and its switch on, so a page can show a switched-off utility as just that.
    function switchedOn(id) {
        const at = features.ids.indexOf(id)
        return at >= 0 && features.installed[at] && features.switched_on[at]
    }

    /// The utilities whose switch `features` writes. The history and the jiggle are written
    /// through their own views, which hold the live answer.
    readonly property var switchedInSettings: [
        "volume-mixer", "output-switcher", "microphone-tools", "system-monitor",
        "network-monitor", "agent-usage", "keep-awake", "clipboard-auto-clear",
        "clipboard-transform", "quick-toggles", "shortcut-guide"
    ]

    /// Whether a utility has a place on its page. Every switch lives in Settings, and one
    /// switched off there goes from its page the way a removed one does.
    function onPage(id) {
        if (id === "clipboard-history") {
            return root.shows(id) && clipboard.enabled
        }
        if (id === "mouse-jiggle") {
            return root.shows(id) && jiggle.mouse_jiggle
        }
        return root.switchedInSettings.includes(id) ? root.switchedOn(id) : root.shows(id)
    }

    /// Whether a page has anything on it, decided in `pages.rs` so the tab strip and the page
    /// itself cannot disagree about whether it should exist.
    function pageShown(which) {
        return features.pages_shown[which] === true
    }

    /// Opening onto a page whose utilities were all removed would show an empty panel, so the
    /// first one still here is chosen instead.
    function landOnSomethingVisible() {
        if (root.pageShown(hub.page)) {
            return
        }
        for (let which = 0; which < features.pages_shown.length; which += 1) {
            if (root.pageShown(which)) {
                hub.page = which
                return
            }
        }
    }

    width: hub.panel_width
    // A panel the length of the screen is one nobody reads, so every page keeps to the height
    // the rest of them use.
    readonly property int tallest: Math.min(720, Screen.desktopAvailableHeight - 24)
    // Two nested margins sit between the layout and the window edge, the card's 6 and the
    // content's 12, and each is paid on both sides.
    height: Math.min(body.implicitHeight + 36, tallest)
    visible: hub.panel_open
    color: "transparent"

    // A Wayland client cannot place an ordinary window, but a layer surface is placed by its
    // anchors and margins, and those are ours. The numbers come from Rust, worked out per
    // open: beside the tray icon, at a remembered spot, or the old bottom right corner.
    LayerShell.Window.anchors: (hub.at_bottom ? LayerShell.Window.AnchorBottom
                                              : LayerShell.Window.AnchorTop)
                             | (hub.at_right ? LayerShell.Window.AnchorRight
                                             : LayerShell.Window.AnchorLeft)
    // Overlay floats over everything, fullscreen included, the way the panel always has.
    // The ordinary panel layer lets fullscreen applications cover it instead. The layer is
    // read when the surface maps, and the panel maps on every open.
    LayerShell.Window.layer: hub.panel_on_top ? LayerShell.Window.LayerOverlay
                                              : LayerShell.Window.LayerTop
    LayerShell.Window.margins: Qt.rect(hub.margin_left, hub.margin_top,
                                       hub.margin_right, hub.margin_bottom)
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand
    LayerShell.Window.scope: "kavverna-panel"
    // Pinned to the window's own screen rather than letting the compositor pick: the active
    // screen follows focus and would drag the panel into a fullscreen game on the other
    // monitor. Placement names a screen when it knows one, and the window follows it.
    LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

    // Falls back to the first screen rather than to root.screen: a value that read the
    // property it feeds would be a binding loop.
    function screenNamed(name) {
        const all = Qt.application.screens
        for (let i = 0; i < all.length; i += 1) {
            if (all[i].name === name) {
                return all[i]
            }
        }
        return all[0]
    }

    Binding on screen {
        when: hub.panel_screen.length > 0
        value: root.screenNamed(hub.panel_screen)
    }

    // The keyboard is on demand, so a surface that was only mapped has none, and Escape, Tab
    // and the clipboard's arrows would wait for a first click into the panel. Asking for it
    // as the panel opens is what makes them work straight away.
    onVisibleChanged: {
        if (visible) {
            panelHadFocus = false
            Qt.callLater(() => root.requestActivate())
        } else {
            lostFocusCheck.stop()
        }
    }

    onActiveChanged: {
        if (active) {
            panelHadFocus = true
            lostFocusCheck.stop()
        } else if (visible && panelHadFocus && !hub.panel_on_top && !hub.ghost_visible) {
            lostFocusCheck.restart()
        }
    }

    // A panel floating over everything never closes on lost focus. It floats so it can sit
    // over a fullscreen window, and a fullscreen window taking the focus back would shut the
    // panel a moment after it opened. The close button, Escape and the tray icon close it
    // instead, which is predictable.
    //
    // Mapping and activation emit transient focus changes. Only an ordinary-layer panel that
    // has genuinely held focus closes, and the delayed recheck lets those transitions settle.
    // A drag holds the pointer and maps the ghost, both of which move the focus around: closing
    // then would take the panel out from under the hand mid-gesture.
    Timer {
        id: lostFocusCheck
        interval: 80
        onTriggered: if (root.visible && root.panelHadFocus && !root.active
                         && !hub.panel_on_top && !hub.ghost_visible) hub.dismiss()
    }

    // A mapped layer surface keeps the layer and the output it was created with: neither a
    // layer change nor a screen change reaches the compositor until the surface is made again.
    // The gap between the two writes is what lets Qt tear the old surface down first.
    Timer {
        id: remapPanel
        interval: 40
        onTriggered: hub.panel_open = true
    }

    function remap() {
        if (hub.panel_open) {
            hub.panel_open = false
            remapPanel.restart()
        }
    }

    /// A placement that changes while the panel is open reaches the compositor the same way:
    /// margins never move a mapped surface here, so the panel would otherwise hold still after
    /// a drag and only appear where it was dropped on the next open. Never mid-drag, since the
    /// ghost is what follows the hand until the button comes up.
    function replace() {
        if (!hub.ghost_visible) {
            root.remap()
        }
    }

    Connections {
        target: hub
        function onPanel_on_topChanged() { root.remap() }
        function onPanel_screenChanged() { root.remap() }
        function onMargin_leftChanged() { root.replace() }
        function onMargin_topChanged() { root.replace() }
        function onMargin_rightChanged() { root.replace() }
        function onMargin_bottomChanged() { root.replace() }
    }

    Shortcut {
        sequence: "Escape"
        onActivated: hub.dismiss()
    }

    // 0 follows the desktop, 1 is the cavern, 2 is its mouth. The palette follows the themes
    // utility: removed, the torch applies and the stored choice waits.
    Theme {
        id: theme
        dark: themeChoice.appearance === 0 ? Application.styleHints.colorScheme !== Qt.Light
                                           : themeChoice.appearance === 1
        name: root.shows("themes") ? themeChoice.theme_name : "torch"
    }

    ThemeView {
        id: themeChoice
    }

    KavvernaPanel {
        id: hub
        Component.onCompleted: {
            root.reportScreens()
            attach()
        }
    }

    AwakeView {
        id: keepAwake
        Component.onCompleted: attach()
    }

    JiggleView {
        id: jiggle
        onMouse_jiggleChanged: features.refresh()
        Component.onCompleted: {
            report_screen(Screen.desktopAvailableWidth, Screen.desktopAvailableHeight)
            attach()
        }
    }

    function reportScreens() {
        const lines = []
        const all = Qt.application.screens
        for (let i = 0; i < all.length; i += 1) {
            const s = all[i]
            lines.push(s.name + "\t" + s.virtualX + "\t" + s.virtualY
                       + "\t" + s.width + "\t" + s.height)
        }
        hub.report_screens(lines.join("\n"))
    }

    Timer {
        id: screenReport
        interval: 50
        onTriggered: root.reportScreens()
    }

    Connections {
        target: Qt.application
        function onScreensChanged() { screenReport.restart() }
    }

    // Screen geometry can change without a screen joining or leaving.
    Instantiator {
        model: Qt.application.screens
        delegate: Connections {
            required property var modelData
            target: modelData
            function onVirtualXChanged() { screenReport.restart() }
            function onVirtualYChanged() { screenReport.restart() }
            function onWidthChanged() { screenReport.restart() }
            function onHeightChanged() { screenReport.restart() }
        }
    }

    MixerView {
        id: mixer
        Component.onCompleted: attach()
    }

    VitalsView {
        id: vitals
        Component.onCompleted: attach()
    }

    AgentUsageView {
        id: agents
        Component.onCompleted: attach()
    }

    ProcessView {
        id: processView
        Component.onCompleted: attach()
    }

    PortsView {
        id: portsView
        Component.onCompleted: attach()
    }

    ClipboardView {
        id: clipboard
        Component.onCompleted: attach()
        // Landed here as well as through pages_shown, which signals only a real change.
        onEnabledChanged: {
            features.refresh()
            root.landOnSomethingVisible()
        }
    }

    FeaturesView {
        id: features
        Component.onCompleted: attach()
        onPages_shownChanged: root.landOnSomethingVisible()
    }

    ShelfView {
        id: shelfBridge
        Component.onCompleted: attach()
    }

    DictationView {
        id: dictation
        Component.onCompleted: attach()
        onModelWanted: settingsPage.openSection = "DICTATION"
    }

    UpdatesView {
        id: updatesView
        Component.onCompleted: attach()
    }

    QuickTogglesView {
        id: quickToggles
        Component.onCompleted: attach()
    }

    GuideView {
        id: guide
        Component.onCompleted: attach()
    }

    ShortcutGuide {
        theme: theme
        guide: guide
        allowed: root.onPage("shortcut-guide")
    }

    DictationPill {
        theme: theme
        view: dictation
        screenNamed: root.screenNamed
    }

    ShelfWindow {
        id: shelfWindow
        theme: theme
        shelf: shelfBridge
        shows: root.shows
        screenNamed: root.screenNamed
    }

    EdgeStrip {
        theme: theme
        shelf: shelfBridge
        shows: root.shows
        home: shelfWindow
        screenNamed: root.screenNamed
    }

    // The shelf's drag ghost, the same gesture as the panel's below. Changing a layer
    // surface's margins never moves it once it is mapped on this compositor (measured with
    // an isolated surface), so the ghost is one still overlay across the screen's free area
    // and the picture moves inside it as an ordinary item.
    Window {
        visible: shelfBridge.ghost_visible
        color: "transparent"
        transientParent: null
        flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput

        LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorLeft
                                 | LayerShell.Window.AnchorRight | LayerShell.Window.AnchorBottom
        LayerShell.Window.layer: LayerShell.Window.LayerOverlay
        LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
        LayerShell.Window.scope: "kavverna-shelf-ghost"
        LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

        Binding on screen {
            when: shelfBridge.ghost_screen.length > 0
            value: root.screenNamed(shelfBridge.ghost_screen)
        }

        // The same free-area measurement the panel's overlay reports, so a shelf drag
        // calibrates even when the panel was never dragged.
        onHeightChanged: if (height > 0 && width > 0 && screen)
                             hub.report_work_area(screen.name, width, height)

        Item {
            x: shelfBridge.ghost_left
            y: shelfBridge.ghost_top
            width: shelfWindow.width
            height: shelfWindow.height

            Image {
                anchors.fill: parent
                anchors.margins: 6
                source: shelfWindow.shelfShot ? shelfWindow.shelfShot.url : ""
            }

            Rectangle {
                anchors.fill: parent
                anchors.margins: 6
                radius: theme.radiusSurface
                color: shelfWindow.shelfShot ? "transparent" : theme.glow
                border.width: 2
                border.color: theme.accent
            }
        }
    }

    // The picture that follows a header drag. The real panel cannot move under the pointer
    // without poisoning the pointer's own readings, so this ghost does the moving and the
    // panel jumps to it on release. One still overlay, transparent to input, with the
    // panel's portrait moving inside it: margins cannot move a mapped layer surface here.
    Window {
        visible: hub.ghost_visible
        color: "transparent"
        transientParent: null
        flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput

        LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorLeft
                                 | LayerShell.Window.AnchorRight | LayerShell.Window.AnchorBottom
        LayerShell.Window.layer: LayerShell.Window.LayerOverlay
        LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
        LayerShell.Window.scope: "kavverna-panel-ghost"
        LayerShell.Window.screenConfiguration: LayerShell.Window.ScreenFromQWindow

        Binding on screen {
            when: hub.ghost_screen.length > 0
            value: root.screenNamed(hub.ghost_screen)
        }

        // The mapped overlay is the one honest report of the screen's free area: the
        // compositor sizes it around every reserved strip, which no Qt property exposes on
        // Wayland. The drag arithmetic corrects itself with the measurement.
        onHeightChanged: if (height > 0 && width > 0 && screen)
                             hub.report_work_area(screen.name, width, height)

        Item {
            x: hub.ghost_left
            y: hub.ghost_top
            width: hub.panel_width
            height: root.height

            Image {
                anchors.fill: parent
                anchors.margins: 6
                source: root.ghostShot ? root.ghostShot.url : ""
            }

            Rectangle {
                anchors.fill: parent
                anchors.margins: 6
                radius: theme.radiusSurface
                color: root.ghostShot ? "transparent" : theme.glow
                border.width: 2
                border.color: theme.accent
            }
        }
    }

    // What the ghost outline shows while the panel is dragged: a picture of the panel as it
    // was at the press, so the drag looks like moving the thing rather than an empty frame.
    property var ghostShot: null

    Rectangle {
        id: skin
        anchors.fill: parent
        anchors.margins: 6
        radius: theme.radiusSurface
        color: theme.surface
        border.width: 1
        border.color: theme.hairline
        // While the ghost carries the panel's portrait, the panel itself goes blank, so the
        // drag reads as the app moving rather than a copy leaving a twin behind. Only blank:
        // hiding the window would tear down the surface and the pointer grab with it. The
        // portrait must exist first, or a fast flick would grab an empty picture.
        opacity: hub.ghost_visible && root.ghostShot ? 0 : 1

        // The header strip is the panel's handle. A MouseArea rather than a DragHandler
        // because the handler never activates on this layer surface under KWin. The panel
        // itself holds still for the whole gesture, so these readings stay clean
        // press-relative offsets; the ghost outline is what follows the hand, and the
        // release places the panel where the ghost is. The readings are the window's own:
        // mapToGlobal answers with the screen's corner on Wayland, not the panel's spot.
        MouseArea {
            id: mover
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 56

            onPressed: (mouse) => {
                skin.grabToImage((shot) => root.ghostShot = shot)
                const at = mover.mapToItem(null, mouse.x, mouse.y)
                hub.drag_begun(Math.round(at.x), Math.round(at.y), root.width, root.height)
            }
            onPositionChanged: (mouse) => {
                if (!pressed) {
                    return
                }
                const at = mover.mapToItem(null, mouse.x, mouse.y)
                hub.drag_preview(Math.round(at.x), Math.round(at.y), root.width, root.height)
            }
            onReleased: hub.drag_commit(root.width, root.height)
        }

        ColumnLayout {
            id: body
            anchors.fill: parent
            anchors.margins: theme.pad
            spacing: theme.pad

            RowLayout {
                Layout.fillWidth: true
                spacing: theme.gap

                // The mark alone, lit the same whether or not a hold is in place: that is the
                // pill's to say beside it, not the logo's.
                Mark {
                    theme: theme
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: theme.gapTight

                    // Filling, because a layout never grows past its widest child: without it
                    // the column stays the title's width and the close button sits beside the
                    // title instead of at the edge.
                    Label {
                        Layout.fillWidth: true
                        text: hub.showing_settings ? "Settings" : "Kavverna"
                        font.pixelSize: theme.textTitle
                        font.bold: true
                        color: theme.primaryText
                    }

                    // Keep awake's state, so it goes when keep awake is removed rather than
                    // reporting on a utility that is no longer there.
                    Rectangle {
                        Layout.alignment: Qt.AlignLeft
                        visible: root.switchedOn("keep-awake")
                        implicitWidth: pill.implicitWidth + 18
                        implicitHeight: 21
                        radius: theme.radius
                        color: keepAwake.awake ? theme.glow : theme.sunken

                        RowLayout {
                            id: pill
                            anchors.centerIn: parent
                            spacing: theme.gapSnug

                            Rectangle {
                                implicitWidth: 7
                                implicitHeight: 7
                                radius: 4
                                color: keepAwake.awake ? theme.warm : theme.secondaryText
                            }

                            Label {
                                text: keepAwake.awake_summary
                                font.pixelSize: theme.textBody
                                font.bold: true
                                color: keepAwake.awake ? theme.warm : theme.secondaryText
                            }
                        }
                    }
                }

                // The panel floats over everything by default and so never closes on lost
                // focus; this is the way out that needs no keyboard and no tray. Dressed like
                // the footer's links, at rest in their colour and lit only under the pointer,
                // and pulled out by its own inset so the glyph, not the hover square, lines up
                // with the content's right edge.
                Pressable {
                    id: closer
                    Layout.alignment: Qt.AlignVCenter
                    Layout.rightMargin: -closer.padding
                    padding: (closer.theme.buttonHeight - closer.theme.iconMedium) / 2
                    theme: theme
                    text: "Close"
                    fill: closer.down ? closer.theme.controlDown
                        : closer.hovered ? closer.theme.control : "transparent"

                    ToolTip.visible: closer.hovered
                    ToolTip.text: closer.text

                    onClicked: hub.dismiss()

                    contentItem: Kirigami.Icon {
                        source: "window-close-symbolic"
                        implicitWidth: closer.theme.iconMedium
                        implicitHeight: closer.theme.iconMedium
                        isMask: true
                        color: closer.hovered ? closer.theme.primaryText : closer.theme.secondaryText
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 42
                radius: theme.radius
                visible: !hub.showing_settings
                color: theme.sunken

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 4
                    spacing: 2

                    Repeater {
                        model: [
                            { icon: "audio-volume-high", name: "Sound", page: root.soundPage,
                              ready: mixer.available,
                              unready: "Sound is waiting for PipeWire" },
                            { icon: "office-chart-area", name: "Monitoring", page: root.monitoringPage,
                              ready: true, unready: "" },
                            { icon: "edit-paste", name: "Clipboard", page: root.clipboardPage,
                              ready: true, unready: "" },
                            { icon: "input-mouse", name: "Tools", page: root.toolsPage,
                              ready: true, unready: "" },
                            { icon: "", name: "Energy", page: root.energyPage,
                              ready: true, unready: "" }
                        ]

                        // Left enabled while its utility is not ready, so the pointer still
                        // finds the hint that says why; the press is what waits.
                        delegate: Pressable {
                            id: tab
                            required property var modelData
                            readonly property bool current: root.page === modelData.page

                            visible: root.pageShown(modelData.page)
                            Layout.fillWidth: visible
                            Layout.fillHeight: true
                            theme: root.panelTheme
                            corner: tab.theme.radiusRow
                            fill: current ? tab.theme.selected : "transparent"
                            text: modelData.name

                            Accessible.role: Accessible.PageTab
                            Accessible.selected: tab.current
                            Accessible.description: modelData.ready ? "" : modelData.unready

                            readonly property color mark: current ? tab.theme.accent
                                : modelData.ready ? tab.theme.secondaryText
                                                  : tab.theme.mutedText

                            ToolTip.visible: tab.hovered
                            ToolTip.text: modelData.ready ? modelData.name : modelData.unready

                            onClicked: if (modelData.ready) hub.page = modelData.page

                            contentItem: Item {
                                Kirigami.Icon {
                                    anchors.centerIn: parent
                                    visible: tab.modelData.icon !== ""
                                    source: tab.modelData.icon
                                    implicitWidth: tab.theme.iconLarge
                                    implicitHeight: tab.theme.iconLarge
                                    isMask: true
                                    color: tab.mark
                                }

                                Bolt {
                                    anchors.centerIn: parent
                                    visible: tab.modelData.icon === ""
                                    color: tab.mark
                                }
                            }
                        }
                    }
                }
            }

            // Only the pages scroll; the header, tabs and footer stay put.
            ScrollView {
                id: scroller
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: pages.implicitHeight
                contentWidth: availableWidth
                clip: true
                // Nothing here is ever meant to be wider than the panel, so a horizontal bar
                // would only ever mean a page had overflowed.
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                // Every page shares this one scroller, so a switch would otherwise open the
                // next page wherever the last one was left, its top hidden above the fold.
                Connections {
                    target: root
                    function onPageChanged() {
                        scroller.contentItem.contentY = 0
                        pageArrival.restart()
                    }
                }

                Connections {
                    target: hub
                    function onShowing_settingsChanged() {
                        scroller.contentItem.contentY = 0
                        pageArrival.restart()
                    }
                }

                // The new page fades in where the old one was; it does not slide, since the
                // window resizes to each page's height and a moving page would fight that.
                NumberAnimation {
                    id: pageArrival
                    target: pages
                    property: "opacity"
                    from: 0
                    to: 1
                    duration: theme.motionCalm
                    easing.type: Easing.OutCubic
                }

                ColumnLayout {
                    id: pages
                    // The scrollbar takes width off the viewport when it appears. Binding to
                    // the flickable's own width instead leaves the content wider than what is
                    // visible, and the right hand side of every row goes off the edge.
                    width: scroller.availableWidth
                    spacing: theme.pad

                EnergySection {
                    theme: theme
                    shows: root.onPage
                    keepAwake: keepAwake
                    visible: !hub.showing_settings && root.page === root.energyPage
                             && root.pageShown(root.energyPage)
                }

                SoundSection {
                    theme: theme
                    shows: root.onPage
                    mixer: mixer
                    visible: !hub.showing_settings && root.page === root.soundPage
                             && root.pageShown(root.soundPage)
                }

                MonitoringSection {
                    theme: theme
                    hub: hub
                    flick: scroller.contentItem
                    shows: root.onPage
                    vitals: vitals
                    agents: agents
                    processes: processView
                    ports: portsView
                    visible: !hub.showing_settings && root.page === root.monitoringPage
                             && root.pageShown(root.monitoringPage)
                }

                ClipboardSection {
                    theme: theme
                    shows: root.onPage
                    clipboard: clipboard
                    shelf: shelfBridge
                    visible: !hub.showing_settings && root.page === root.clipboardPage
                             && root.pageShown(root.clipboardPage)
                    // Choosing an entry puts it on the clipboard, so the panel gets out of the way
                    // for the paste that follows.
                    onPicked: hub.dismiss()
                }

                ToolsSection {
                    theme: theme
                    shows: root.onPage
                    hub: hub
                    jiggle: jiggle
                    dictation: dictation
                    toggles: quickToggles
                    visible: !hub.showing_settings && root.page === root.toolsPage
                             && root.pageShown(root.toolsPage)
                    onSettingsWanted: {
                        settingsPage.openSection = "TOOLS"
                        hub.show_settings(true)
                    }
                    onDictationSettingsWanted: {
                        settingsPage.openSection = "DICTATION"
                        hub.show_settings(true)
                    }
                }

                SettingsPage {
                    id: settingsPage
                    theme: theme
                    hub: hub
                    keepAwake: keepAwake
                    jiggle: jiggle
                    themeChoice: themeChoice
                    clipboard: clipboard
                    features: features
                    mixer: mixer
                    shelf: shelfBridge
                    dictation: dictation
                    updates: updatesView
                    shows: root.shows
                    switchedOn: root.switchedOn
                    visible: hub.showing_settings
                }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: theme.hairline
            }

            RowLayout {
                Layout.fillWidth: true

                FooterAction {
                    theme: theme
                    source: hub.showing_settings ? "go-previous" : "configure"
                    text: hub.showing_settings ? "Back" : "Settings"
                    onClicked: hub.show_settings(!hub.showing_settings)
                }

                Item { Layout.fillWidth: true }

                FooterAction {
                    theme: theme
                    source: "application-exit"
                    text: "Quit"
                    onClicked: Qt.quit()
                }
            }
        }
    }
}
