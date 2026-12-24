// SPDX-License-Identifier: MIT OR Apache-2.0

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents3

// Turns the password field of Plasma's lock screen into a PIN box while
// pam_linux_pin_tpm asks for a PIN. PAM alone decides who gets in; this only
// changes how the question looks. If Plasma's lock screen ever changes so much
// that the field is not found, it stays as it is and still works.
Item {
    id: pinMode

    required property Item lockScreen

    readonly property bool turkish: Qt.locale().name.startsWith("tr")
    property Item block: null
    readonly property Item box: block?.mainPasswordBox ?? null

    // What pam_linux_pin_tpm says. Unknown messages are shown as they are.
    readonly property var messages: turkish ? ({
        "Wrong PIN.": "PIN yanlış.",
        "Wrong PIN, 2 attempts left.": "PIN yanlış, 2 deneme hakkın kaldı.",
        "Wrong PIN, 1 attempt left.": "PIN yanlış, 1 deneme hakkın kaldı.",
        "Wrong PIN. It is now blocked; use your password.": "PIN yanlış ve engellendi. Şifreni kullan.",
        "PIN is blocked after too many wrong attempts. Use your password.": "Çok fazla yanlış deneme yapıldığı için PIN engellendi. Şifreni kullan.",
        "The PIN cannot be checked right now. Use your password.": "PIN şu an kontrol edilemiyor. Şifreni kullan."
    }) : ({})

    // PAM is waiting for a PIN right now.
    property bool pinAsked: false
    // The PIN can be used, even if the password is being asked for.
    property bool pinOffered: false
    property bool preferPassword: false
    property bool pinSent: false
    // The module takes a password at its prompt too, so typing one just works.
    readonly property bool showPin: pinAsked && !preferPassword && !/[^0-9]/.test(box?.text ?? "")

    function findBlock(item: Item): Item {
        if (item.mainPasswordBox !== undefined && item.passwordResult !== undefined) {
            return item;
        }
        for (const child of item.children) {
            const found = findBlock(child);
            if (found) {
                return found;
            }
        }
        return null;
    }

    function skipPin() {
        if (pinAsked && preferPassword) {
            pinAsked = false;
            authenticator.respond("");
        }
    }

    function askAgain() {
        lockScreen.clearPassword();
        authenticator.stopAuthenticating();
        authenticator.startAuthenticating();
    }

    Component.onCompleted: {
        block = findBlock(lockScreen);
        if (!box) {
            console.warn("linux-pin-tpm: no password field found, leaving the lock screen as it is");
            return;
        }
        box.background = frame.createObject(box);
        toggle.createObject(box.parent.parent);
    }

    Connections {
        target: authenticator

        // The greeter can only take an answer, or be restarted, after this
        // signal has returned. Hence callLater.
        function onPromptForSecretChanged() {
            pinMode.pinAsked = authenticator.promptForSecret.startsWith("PIN");
            if (pinMode.pinAsked) {
                pinMode.pinOffered = true;
                pinMode.pinSent = false;
                Qt.callLater(pinMode.skipPin);
            } else if (pinMode.pinSent) {
                // Wrong PIN, and PAM moved on to the password. Offer the PIN
                // once more. If it is blocked by now, PAM asks for the
                // password at once and we end up below.
                pinMode.pinSent = false;
                Qt.callLater(pinMode.askAgain);
            } else if (!pinMode.preferPassword) {
                pinMode.pinOffered = false;
            }
        }
    }

    Connections {
        target: pinMode.lockScreen

        function onNotificationChanged() {
            let lines = pinMode.lockScreen.notification.split("\n");
            // After "wrong and blocked", "blocked" adds nothing.
            if (lines.length > 1 && lines[lines.length - 1].startsWith("PIN is blocked")) {
                lines.pop();
            }
            pinMode.lockScreen.notification = lines.map(line => pinMode.messages[line] ?? line).join("\n");
        }
    }

    Connections {
        target: pinMode.block

        function onPasswordResult(password) {
            pinMode.lockScreen.notification = "";
            pinMode.pinSent = pinMode.pinAsked && /^[0-9]{6,12}$/.test(password);
        }
    }

    Binding {
        target: pinMode.box
        property: "placeholderText"
        value: "" // the frame shows it, see below
        when: pinMode.showPin
    }
    Binding {
        target: pinMode.box
        property: "horizontalAlignment"
        value: TextInput.AlignHCenter
        when: pinMode.showPin
    }
    Binding {
        target: pinMode.box
        property: "inputMethodHints"
        value: Qt.ImhDigitsOnly | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
        when: pinMode.showPin
    }
    Binding {
        target: pinMode.box
        property: "font.letterSpacing"
        value: 4
        when: pinMode.showPin && (pinMode.box?.text.length ?? 0) > 0
    }

    Component {
        id: frame

        Rectangle {
            implicitHeight: Kirigami.Units.gridUnit * 2.5
            color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.85)
            radius: Kirigami.Units.cornerRadius

            // Qt hides a centered placeholder while the field has the focus.
            PlasmaComponents3.Label {
                objectName: "pinHint"
                anchors.centerIn: parent
                visible: pinMode.showPin && pinMode.box.text.length === 0
                text: "PIN"
                opacity: 0.6
            }

            border.width: pinMode.box.activeFocus ? 2 : 1
            border.color: pinMode.box.activeFocus ? Kirigami.Theme.highlightColor : Qt.alpha(Kirigami.Theme.textColor, 0.4)
        }
    }

    Component {
        id: toggle

        PlasmaComponents3.ToolButton {
            objectName: "pinToggle"
            Layout.alignment: Qt.AlignHCenter
            visible: pinMode.pinOffered && pinMode.block.passwordInputVisible
            enabled: !authenticator.pamTimeout
            text: pinMode.preferPassword
                ? (pinMode.turkish ? "PIN kullan" : "Use PIN")
                : (pinMode.turkish ? "Bunun yerine şifre kullan" : "Use password instead")
            onClicked: {
                pinMode.preferPassword = !pinMode.preferPassword;
                pinMode.lockScreen.notification = "";
                pinMode.lockScreen.clearPassword();
                if (pinMode.preferPassword) {
                    pinMode.skipPin();
                } else {
                    pinMode.askAgain();
                }
            }
        }
    }
}
