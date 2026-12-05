import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: monitoringOrder

    required property var features
    required property var hub
    required property var shows
    required property var switchedOn

    title: "MONITORING PAGE"
    detail: "What it reads, the order of its cards"
    spacing: monitoringOrder.theme.gapSnug
    visible: monitoringOrder.shows("system-monitor") || monitoringOrder.shows("network-monitor")
             || monitoringOrder.shows("agent-usage")

    UtilitySwitch {
        theme: monitoringOrder.theme
        features: monitoringOrder.features
        shows: monitoringOrder.shows
        switchedOn: monitoringOrder.switchedOn
        feature: "system-monitor"
    }

    UtilitySwitch {
        theme: monitoringOrder.theme
        features: monitoringOrder.features
        shows: monitoringOrder.shows
        switchedOn: monitoringOrder.switchedOn
        feature: "network-monitor"
    }

    UtilitySwitch {
        theme: monitoringOrder.theme
        features: monitoringOrder.features
        shows: monitoringOrder.shows
        switchedOn: monitoringOrder.switchedOn
        feature: "agent-usage"
    }

    /// The card just moved, and which way, so the keyboard stays on its arrow when the
    /// list is rebuilt in the new order.
    property string moved: ""
    property int movedWay: 0
    readonly property bool anyOn: monitoringOrder.switchedOn("system-monitor")
                                  || monitoringOrder.switchedOn("network-monitor")
                                  || monitoringOrder.switchedOn("agent-usage")

    function move(card, way) {
        const order = monitoringOrder.hub.monitoring_order
        const at = order.indexOf(card)
        monitoringOrder.moved = card
        monitoringOrder.movedWay = way
        monitoringOrder.hub.place_monitoring_card(card, way < 0 ? order[at - 1] : (order[at + 2] ?? ""))
    }

    Label {
        Layout.fillWidth: true
        visible: monitoringOrder.anyOn
        text: "Top to bottom. Cards can also be dragged by their heading on the page, "
              + "or moved with Alt and the arrow keys."
        font.pixelSize: monitoringOrder.theme.textBody
        color: monitoringOrder.theme.secondaryText
        wrapMode: Text.WordWrap
    }

    Repeater {
        model: monitoringOrder.hub.monitoring_order

        delegate: RowLayout {
            id: orderRow

            required property int index
            required property string modelData
            readonly property string need: monitoringOrder.hub.monitoring_needs[orderRow.index] ?? ""
            readonly property bool present: monitoringOrder.switchedOn(orderRow.need)

            Layout.fillWidth: true
            visible: monitoringOrder.anyOn
            spacing: monitoringOrder.theme.gapTight

            Component.onCompleted: {
                if (orderRow.modelData !== monitoringOrder.moved) {
                    return
                }
                const button = monitoringOrder.movedWay < 0 && up.enabled ? up
                             : down.enabled ? down : up
                button.forceActiveFocus(Qt.TabFocusReason)
                monitoringOrder.moved = ""
            }

            Label {
                Layout.fillWidth: true
                text: monitoringOrder.hub.monitoring_titles[orderRow.index] ?? orderRow.modelData
                font.pixelSize: monitoringOrder.theme.textBody
                color: orderRow.present ? monitoringOrder.theme.primaryText : monitoringOrder.theme.mutedText
                elide: Text.ElideRight
            }

            Label {
                visible: !orderRow.present
                text: monitoringOrder.shows(orderRow.need) ? "off" : "removed"
                font.pixelSize: monitoringOrder.theme.textSmall
                color: monitoringOrder.theme.mutedText
            }

            IconButton {
                id: up
                theme: monitoringOrder.theme
                source: "go-up-symbolic"
                size: monitoringOrder.theme.iconSmall
                text: "Move " + (monitoringOrder.hub.monitoring_titles[orderRow.index] ?? "") + " up"
                enabled: orderRow.index > 0
                onClicked: monitoringOrder.move(orderRow.modelData, -1)
            }

            IconButton {
                id: down
                theme: monitoringOrder.theme
                source: "go-down-symbolic"
                size: monitoringOrder.theme.iconSmall
                text: "Move " + (monitoringOrder.hub.monitoring_titles[orderRow.index] ?? "") + " down"
                enabled: orderRow.index < monitoringOrder.hub.monitoring_order.length - 1
                onClicked: monitoringOrder.move(orderRow.modelData, 1)
            }
        }
    }

    PillButton {
        theme: monitoringOrder.theme
        Layout.fillWidth: true
        visible: monitoringOrder.anyOn
        text: "Reset order"
        onClicked: monitoringOrder.hub.reset_monitoring_order()
    }
}
