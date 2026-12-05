import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var shelf
    required property var shows

    title: "SHELF"
    detail: "Edge strip, where it hangs, what survives a restart"
    spacing: section.theme.pad
    visible: section.shows("shelf")

    SettingRow {
        theme: section.theme
        title: "Keep a strip on the screen edge"
        detail: "A thin landing zone. Dragging onto it opens the shelf, and so does clicking it."
        on: section.shelf.edge_strip
        onToggled: (value) => section.shelf.choose_edge_strip(value)
    }

    ChoiceRow {
        theme: section.theme
        title: "Which edge"
        detail: "Where the strip lives, and where the shelf hangs until it is dragged somewhere. Drag the shelf by its header to place it exactly."
        choices: [
            { label: "Right", value: 0 },
            { label: "Left", value: 1 }
        ]
        current: section.shelf.strip_on_left ? 1 : 0
        onPicked: (value) => section.shelf.choose_strip_edge(value === 1)
    }

    SettingRow {
        theme: section.theme
        title: "Keep the shelf across restarts"
        detail: "What was shelved is still there next time. Off, the shelf starts empty and its staged copies are removed."
        on: section.shelf.keep_across_restarts
        onToggled: (value) => section.shelf.choose_keep_across_restarts(value)
    }

    SettingRow {
        theme: section.theme
        title: "Remove items after a drop lands"
        detail: "A drag something accepted takes the item off the shelf. A cancelled drag always keeps it."
        on: section.shelf.remove_after_drop
        onToggled: (value) => section.shelf.choose_remove_after_drop(value)
    }
}
