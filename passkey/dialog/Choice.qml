// SPDX-License-Identifier: MIT OR Apache-2.0
// A few words next to each other, of which one is chosen.
import QtQuick

Row {
    id: choice
    property Look look
    property string name
    property var options: [] // [value, words]
    property string value
    signal chosen(value: string)
    spacing: 6
    Repeater {
        model: choice.options
        Rectangle {
            id: one
            required property var modelData
            readonly property bool on: modelData[0] === choice.value
            width: words.implicitWidth + 24; height: 30; radius: 5
            color: on ? choice.look.blue : hover.hovered ? Qt.alpha(choice.look.ink, 0.06) : choice.look.field
            border.width: activeFocus ? 2 : 1
            border.color: activeFocus ? choice.look.ink : on ? choice.look.blue : choice.look.line
            activeFocusOnTab: true
            Accessible.role: Accessible.RadioButton
            Accessible.name: choice.name + ": " + modelData[1]
            Accessible.checkable: true
            Accessible.checked: on
            Accessible.onPressAction: choice.chosen(modelData[0])
            Keys.onSpacePressed: choice.chosen(modelData[0])
            Keys.onReturnPressed: choice.chosen(modelData[0])
            Label { id: words; look: choice.look; anchors.centerIn: parent; font.pixelSize: 13; color: one.on ? "white" : choice.look.ink; text: one.modelData[1] }
            TapHandler { onTapped: choice.chosen(one.modelData[0]) }
            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        }
    }
}
