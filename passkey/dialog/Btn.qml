// SPDX-License-Identifier: MIT OR Apache-2.0
import QtQuick

Rectangle {
    id: btn
    property Look look
    property alias text: caption.text
    property bool primary: false
    signal clicked()
    width: Math.max(108, caption.implicitWidth + 36); height: 36; radius: 5
    opacity: enabled ? 1 : 0.45
    color: primary ? Qt.lighter(look.blue, hover.hovered ? 1.12 : 1) : hover.hovered ? Qt.alpha(look.ink, 0.06) : look.field
    border.width: activeFocus ? 2 : 1
    border.color: activeFocus ? look.ink : primary ? look.blue : look.line
    activeFocusOnTab: visible && enabled
    Accessible.role: Accessible.Button
    Accessible.name: text
    Keys.onSpacePressed: clicked()
    Keys.onReturnPressed: clicked()
    Keys.onEnterPressed: clicked()
    Label { id: caption; look: btn.look; anchors.centerIn: parent; color: btn.primary ? "white" : btn.look.ink }
    TapHandler { onTapped: btn.clicked() }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
}
