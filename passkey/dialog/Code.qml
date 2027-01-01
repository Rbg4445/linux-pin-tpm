// SPDX-License-Identifier: MIT OR Apache-2.0
// A command to copy.
import QtQuick

Rectangle {
    id: code
    property Look look
    property alias text: input.text
    height: 40; radius: 5; color: look.field; border.color: look.line
    TextInput {
        id: input
        anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
        verticalAlignment: TextInput.AlignVCenter; readOnly: true; selectByMouse: true
        color: code.look.ink; selectionColor: code.look.blue; font.family: "monospace"; font.pixelSize: 13
    }
}
