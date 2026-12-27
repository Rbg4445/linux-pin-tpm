// SPDX-License-Identifier: MIT OR Apache-2.0
import QtQuick

Label {
    id: link
    signal clicked()
    color: look.link
    font.underline: activeFocus || hover.hovered
    activeFocusOnTab: visible
    Accessible.role: Accessible.Link
    Accessible.name: text
    Keys.onSpacePressed: clicked()
    Keys.onReturnPressed: clicked()
    TapHandler { onTapped: link.clicked() }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
}
