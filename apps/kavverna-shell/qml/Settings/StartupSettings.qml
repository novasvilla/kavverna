import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../Shared"

Section {
    id: section

    required property var hub
    required property var keepAwake

    title: "STARTUP"
    detail: "Starting with the session, restoring a hold"
    spacing: section.theme.pad

    SettingRow {
        theme: section.theme
        title: "Start with the system"
        detail: "Adds a desktop entry to the session autostart folder."
        on: section.hub.launch_at_login
        onToggled: (value) => section.hub.choose_launch_at_login(value)
    }

    SettingRow {
        theme: section.theme
        title: "Restore keep awake on start"
        detail: "Puts back the hold that was running when Kavverna last closed, minus the time that passed."
        on: section.keepAwake.restore_on_start
        onToggled: (value) => section.keepAwake.choose_restore_on_start(value)
    }
}
