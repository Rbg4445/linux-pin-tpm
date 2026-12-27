// SPDX-License-Identifier: MIT OR Apache-2.0
// Shows `on` and asks for the other state; whoever is asked changes `on`.
import QtQuick

Rectangle {
    id: toggle
    property Look look
    property string name
    property bool on: false
    signal clicked()
    width: 44; height: 24; radius: 12
    opacity: enabled ? 1 : 0.45
    color: on ? look.good : look.field
    border.width: activeFocus ? 2 : 1
    border.color: activeFocus ? look.ink : on ? look.good : look.dim
    activeFocusOnTab: visible && enabled
    Accessible.role: Accessible.CheckBox
    Accessible.name: name
    Accessible.checkable: true
    Accessible.checked: on
    Accessible.onToggleAction: clicked()
    Accessible.onPressAction: clicked()
    Keys.onSpacePressed: clicked()
    Rectangle {
        x: toggle.on ? 23 : 5; anchors.verticalCenter: parent.verticalCenter
        width: 16; height: 16; radius: 8
        color: toggle.on ? (toggle.look.dark ? "#10231d" : "white") : toggle.look.dim
        Behavior on x { NumberAnimation { duration: 120 } }
    }
    TapHandler { onTapped: toggle.clicked() }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
}
