// SPDX-License-Identifier: MIT OR Apache-2.0
// Asks for the PIN. `bridge.message` holds what the agent says, as JSON;
// whatever is put into `bridge.answer` goes back to it.
import QtQuick
import QtQuick.Window

Window {
    id: win

    property string page: "" // pin, choose, checking, done, problem
    property bool create: false
    property string site
    property var accounts: []
    property int current: 0
    property string note
    property string problem
    readonly property var account: accounts[current] ?? { name: "", display: "" }

    readonly property bool turkish: Qt.locale().name.startsWith("tr")
    function say(english: string, turkishText: string): string { return turkish ? turkishText : english }

    readonly property bool dark: Qt.styleHints.colorScheme === Qt.Dark
    readonly property color accent: "#3daee9"
    readonly property color ink: dark ? "#eff0f1" : "#1b2229"
    readonly property color dim: dark ? "#a1a9b1" : "#5f6b76"
    readonly property color paper: dark ? "#202326" : "#ffffff"
    readonly property color band: dark ? "#292c30" : "#f1f4f6"
    readonly property color line: dark ? "#4d5257" : "#c9d1d8"
    readonly property color strong: dark ? "#2980b9" : "#1769a8"

    width: 380; height: 440
    minimumWidth: width; maximumWidth: width; minimumHeight: height; maximumHeight: height
    x: Screen.virtualX + (Screen.width - width) / 2; y: Screen.virtualY + (Screen.height - height) / 3
    flags: Qt.Dialog | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    title: "linux-pin-tpm"
    color: "transparent"

    function answer(text: string) { bridge.answer = text }
    function submit() {
        if (page === "choose") {
            page = "pin"
        } else if (page === "pin" && pin.acceptableInput) {
            page = "checking"
            answer("pin " + current + " " + pin.text)
            pin.clear()
        } else if (page === "problem" || page === "done") {
            Qt.quit()
        }
    }
    function cancel() { if (page === "choose") page = "pin"; else Qt.quit() }

    function hear(message: var) {
        if (message === "done") {
            page = "done"
            leave.interval = 1600
            leave.start()
        } else if (message.question) {
            create = message.question.create
            site = message.question.site
            accounts = message.question.accounts
            page = "pin"
        } else if (message.wrong) {
            note = say("Wrong PIN. " + message.wrong + (message.wrong === 1 ? " attempt left." : " attempts left."),
                       "PIN yanlış. " + message.wrong + " deneme hakkın kaldı.")
            page = "pin"
            shake.restart()
        } else if (message.problem) {
            problem = {
                exists: say("This computer already has a passkey for this account.",
                            "Bu bilgisayarda bu hesap için zaten bir passkey var."),
                blocked: say("Too many wrong PINs. Wait a few minutes, or sign in another way.",
                             "Çok fazla yanlış PIN girildi. Birkaç dakika bekle ya da başka bir yolla giriş yap."),
                stale: say("This passkey belongs to an earlier PIN and no longer works. Sign in another way and create a new one.",
                           "Bu passkey eski bir PIN'e ait, artık çalışmıyor. Başka bir yolla giriş yapıp yenisini oluştur."),
                nopin: say("No PIN is set for this account.", "Bu hesap için PIN ayarlanmamış.")
            }[message.problem] ?? say("Something went wrong. Sign in another way.",
                                      "Bir şeyler ters gitti. Başka bir yolla giriş yap.")
            page = "problem"
            leave.interval = 20000
            leave.start()
        }
    }
    onPageChanged: if (page === "pin") pin.forceActiveFocus(); else keys.forceActiveFocus()
    Connections {
        target: bridge
        function onValueChanged(key: string, value: var) { if (key === "message") win.hear(JSON.parse(value)) }
    }
    Timer { id: leave; onTriggered: Qt.quit() }

    component Label: Text {
        color: win.ink; font.pixelSize: 14; elide: Text.ElideRight
        // Websites choose some of the text.
        textFormat: Text.PlainText
    }
    component Btn: Rectangle {
        property alias text: caption.text
        property bool primary: false
        signal clicked()
        width: 156; height: 34; radius: 5; opacity: enabled ? 1 : 0.45
        color: primary ? win.strong : win.paper
        border.color: primary ? win.strong : win.line
        Label { id: caption; anchors.centerIn: parent; font.pixelSize: 13; color: parent.primary ? "white" : win.ink }
        TapHandler { onTapped: parent.clicked() }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }
    component KeyIcon: Item {
        width: 22; height: 22
        Rectangle { x: 1; y: 6; width: 10; height: 10; radius: 5; color: "transparent"; border.width: 2; border.color: win.dim }
        Rectangle { x: 11; y: 10; width: 10; height: 2; color: win.dim }
        Rectangle { x: 16; y: 11; width: 2; height: 4; color: win.dim }
        Rectangle { x: 19; y: 11; width: 2; height: 5; color: win.dim }
    }

    Rectangle {
        anchors.fill: parent; radius: 10; color: win.paper; border.color: win.line
        DragHandler { target: null; onActiveChanged: if (active) win.startSystemMove() }

        Item {
            id: keys
            focus: true
            Keys.onReturnPressed: win.submit()
            Keys.onEnterPressed: win.submit()
            Keys.onEscapePressed: win.cancel()
            Keys.onUpPressed: if (win.page === "choose" && win.current > 0) win.current--
            Keys.onDownPressed: if (win.page === "choose" && win.current < win.accounts.length - 1) win.current++
        }

        Rectangle {
            x: 18; y: 15; width: 18; height: 18; radius: 5; color: win.accent
            Text { anchors.centerIn: parent; text: "•••"; color: "white"; font.pixelSize: 8; font.bold: true }
        }
        Label { x: 44; y: 16; text: "linux-pin-tpm"; font.pixelSize: 12; color: win.dim }
        Label {
            anchors { right: parent.right; rightMargin: 12; top: parent.top; topMargin: 8 }
            width: 24; horizontalAlignment: Text.AlignHCenter; text: "×"; font.pixelSize: 20; color: win.dim
            TapHandler { onTapped: Qt.quit() }
        }
        Label {
            x: 20; y: 50; font.pixelSize: 18; font.bold: true
            text: win.page === "choose" ? win.say("Choose a passkey", "Passkey seç")
                : win.page === "problem" ? win.say("That did not work", "Olmadı")
                : win.create ? win.say("Create a passkey", "Passkey oluştur")
                : win.say("Sign in with a passkey", "Passkey ile giriş yap")
        }

        Item {
            visible: win.page !== "choose" && win.site !== ""; x: 20; y: 86; width: 340; height: 42
            KeyIcon { y: 9 }
            Label { x: 34; y: 1; width: 300; text: win.account.name || win.account.display }
            Label {
                x: 34; y: 21; width: 300; font.pixelSize: 12; color: win.dim; elide: Text.ElideLeft
                text: win.say("Passkey for " + win.site, win.site + " için passkey")
            }
        }

        Item {
            visible: win.page === "pin" || win.page === "checking"; anchors.fill: parent
            Label {
                y: 164; anchors.horizontalCenter: parent.horizontalCenter; font.pixelSize: 15
                text: win.say("Type this computer's PIN", "Bu bilgisayarın PIN'ini yaz")
            }
            Rectangle {
                id: box
                y: 198; x: (parent.width - width) / 2; width: 240; height: 42; radius: 5; clip: true
                color: win.band; border.width: 2; border.color: win.note ? "#da4453" : win.accent
                TextInput {
                    id: pin
                    anchors { fill: parent; margins: 8 }
                    horizontalAlignment: TextInput.AlignHCenter; verticalAlignment: TextInput.AlignVCenter
                    color: win.ink; font.pixelSize: 20; echoMode: TextInput.Password; passwordCharacter: "●"
                    passwordMaskDelay: 0; maximumLength: 12; enabled: win.page === "pin"
                    inputMethodHints: Qt.ImhDigitsOnly | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                    validator: RegularExpressionValidator { regularExpression: /[0-9]{6,12}/ }
                    onTextEdited: win.note = ""
                    Keys.onReturnPressed: win.submit()
                    Keys.onEnterPressed: win.submit()
                    Keys.onEscapePressed: win.cancel()
                }
                SequentialAnimation {
                    id: shake
                    loops: 2
                    XAnimator { target: box; to: 62; duration: 45 }
                    XAnimator { target: box; to: 78; duration: 90 }
                    XAnimator { target: box; to: 70; duration: 45 }
                }
            }
            Label {
                y: 254; anchors.horizontalCenter: parent.horizontalCenter; font.pixelSize: 13
                color: win.page === "checking" ? win.dim : "#da4453"
                text: win.page === "checking" ? win.say("Checking…", "Kontrol ediliyor…") : win.note
            }
            Label {
                visible: win.page === "pin" && win.accounts.length > 1; x: 20; y: 338
                font.pixelSize: 13; color: win.dark ? win.accent : win.strong
                text: win.say("Choose another passkey", "Başka bir passkey seç")
                TapHandler { onTapped: win.page = "choose" }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
            }
        }

        Item {
            visible: win.page === "done"; anchors.fill: parent
            Rectangle {
                y: 160; anchors.horizontalCenter: parent.horizontalCenter
                width: 64; height: 64; radius: 32; color: "#27ae60"
                Rectangle { x: 17; y: 33; width: 16; height: 5; radius: 2; color: "white"; rotation: 45 }
                Rectangle { x: 24; y: 28; width: 28; height: 5; radius: 2; color: "white"; rotation: -45 }
            }
            Label {
                y: 242; width: 340; horizontalAlignment: Text.AlignHCenter
                anchors.horizontalCenter: parent.horizontalCenter; font.pixelSize: 17
                text: win.create ? win.say("Passkey saved", "Passkey kaydedildi")
                    : win.say("Welcome!", "Merhaba!")
            }
        }

        Label {
            visible: win.page === "problem"; x: 30; y: 170; width: 320
            horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap; font.pixelSize: 15
            text: win.problem
        }

        ListView {
            visible: win.page === "choose"; x: 12; y: 92; width: 356; height: 270; spacing: 2; clip: true
            model: win.accounts; currentIndex: win.current
            delegate: Rectangle {
                required property int index
                required property var modelData
                width: 356; height: 50; radius: 6
                color: index === win.current ? Qt.alpha(win.accent, 0.18) : "transparent"
                KeyIcon { x: 14; y: 14 }
                Label { x: 48; y: 7; width: 296; text: parent.modelData.name || parent.modelData.display }
                Label { x: 48; y: 27; width: 296; text: parent.modelData.display; font.pixelSize: 12; color: win.dim }
                TapHandler { onTapped: { win.current = parent.index; win.page = "pin" } }
            }
        }

        Rectangle {
            x: 1; y: 376; width: parent.width - 2; height: 63; radius: 10; color: win.band
            Rectangle { width: parent.width; height: 12; color: parent.color }
            Rectangle { width: parent.width; height: 1; color: win.line }
            Row {
                anchors.centerIn: parent; spacing: 14
                Btn {
                    visible: win.page !== "done" && win.page !== "problem"
                    text: win.page === "choose" ? win.say("Back", "Geri") : win.say("Cancel", "Vazgeç")
                    onClicked: win.cancel()
                }
                Btn {
                    primary: true; enabled: win.page !== "checking" && (win.page !== "pin" || pin.acceptableInput)
                    text: win.page === "choose" ? win.say("Continue", "Devam")
                        : win.page === "done" || win.page === "problem" ? win.say("OK", "Tamam")
                        : win.create ? win.say("Save", "Kaydet") : win.say("Sign in", "Giriş yap")
                    onClicked: win.submit()
                }
            }
        }
    }
}
