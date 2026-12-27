// SPDX-License-Identifier: MIT OR Apache-2.0
import QtQuick

Item {
    id: field
    property Look look
    property bool wrong: false
    property alias label: name.text
    property alias text: input.text
    readonly property bool complete: input.acceptableInput
    signal edited()
    signal accepted()
    signal cancelled()
    function clear() { input.clear() }
    function take() { input.forceActiveFocus() }
    function shake() { shaking.restart() }
    height: 62
    Label { id: name; look: field.look; font.pixelSize: 13; color: field.look.dim }
    Rectangle {
        id: box
        y: 22; width: parent.width; height: 40; radius: 5; clip: true; color: field.look.field
        border.width: input.activeFocus || field.wrong ? 2 : 1
        border.color: field.wrong ? field.look.bad : input.activeFocus ? field.look.blue : field.look.line
        TextInput {
            id: input
            anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
            verticalAlignment: TextInput.AlignVCenter
            color: field.look.ink; font.pixelSize: 18; font.letterSpacing: 3
            echoMode: TextInput.Password; passwordCharacter: "●"; passwordMaskDelay: 0; maximumLength: 12
            activeFocusOnTab: field.visible
            inputMethodHints: Qt.ImhDigitsOnly | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
            validator: RegularExpressionValidator { regularExpression: /[0-9]{6,12}/ }
            Accessible.name: field.label
            onTextEdited: field.edited()
            Keys.onReturnPressed: field.accepted()
            Keys.onEnterPressed: field.accepted()
            Keys.onEscapePressed: field.cancelled()
        }
    }
    SequentialAnimation {
        id: shaking
        loops: 2
        XAnimator { target: box; to: -8; duration: 45 }
        XAnimator { target: box; to: 8; duration: 90 }
        XAnimator { target: box; to: 0; duration: 45 }
    }
}
