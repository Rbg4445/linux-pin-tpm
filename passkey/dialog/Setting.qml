// SPDX-License-Identifier: MIT OR Apache-2.0
// One line of the settings: what it is, what it means, and at the right what
// changes it.
import QtQuick

Item {
    id: setting
    property Look look
    property string name
    property string about
    default property alias control: right.data
    width: parent ? parent.width : 0; height: about ? 54 : 42
    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: setting.look.line; opacity: 0.6 }
    Column {
        anchors { left: parent.left; right: right.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
        spacing: 2
        Label { look: setting.look; width: parent.width; text: setting.name }
        Label { look: setting.look; width: parent.width; visible: setting.about !== ""; font.pixelSize: 12; color: setting.look.dim; text: setting.about }
    }
    Row {
        id: right
        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
        spacing: 12
    }
}
