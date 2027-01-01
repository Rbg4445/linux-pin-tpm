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
    readonly property bool ssh: site.startsWith("ssh:")
    property var accounts: []
    property int current: 0
    property string note
    property string problem
    readonly property var account: accounts[current] ?? { name: "", display: "" }

    width: 700; height: 400
    minimumWidth: width; maximumWidth: width; minimumHeight: height; maximumHeight: height
    x: Screen.virtualX + (Screen.width - width) / 2; y: Screen.virtualY + (Screen.height - height) / 3
    flags: Qt.Dialog | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    title: "PinGuin"

    Look { id: theme }

    function answer(text: string) { bridge.answer = text }
    function submit() {
        if (page === "choose") {
            page = "pin"
        } else if (page === "pin" && pin.complete) {
            page = "checking"
            answer("pin " + current + " " + pin.text)
            pin.clear()
        } else if (page === "problem" || page === "done") {
            if (page === "problem") answer("seen")
            Qt.quit()
        }
    }
    function cancel() { if (page === "choose") page = "pin"; else Qt.quit() }

    function hear(message: var) {
        if (message === "done") {
            page = "done"
            leave.interval = choices.leave === "fast" ? 250 : 1600
            leave.start()
        } else if (message.question) {
            create = message.question.create
            site = message.question.site
            accounts = message.question.accounts
            page = "pin"
        } else if (message.about) {
            create = true
            site = message.about
        } else if (message.wrong) {
            note = theme.say("Wrong PIN. " + message.wrong + (message.wrong === 1 ? " attempt left." : " attempts left."),
                       "PIN yanlış. " + message.wrong + " deneme hakkın kaldı.")
            page = "pin"
            pin.shake()
        } else if (message.problem) {
            problem = {
                exists: theme.say("This computer already has a passkey for this account.",
                            "Bu bilgisayarda bu hesap için zaten bir passkey var."),
                blocked: theme.say("Too many wrong PINs. Wait a few minutes, or sign in another way.",
                             "Çok fazla yanlış PIN girildi. Birkaç dakika bekle ya da başka bir yolla giriş yap."),
                stale: theme.say("This passkey belongs to an earlier PIN and no longer works. Sign in another way and create a new one.",
                           "Bu passkey eski bir PIN'e ait, artık çalışmıyor. Başka bir yolla giriş yapıp yenisini oluştur."),
                nopin: theme.say("No PIN is set for this account.", "Bu hesap için PIN ayarlanmamış.")
            }[message.problem] ?? theme.say("Something went wrong. Sign in another way.",
                                      "Bir şeyler ters gitti. Başka bir yolla giriş yap.")
            page = "problem"
            leave.interval = 20000
            leave.start()
        }
    }
    onPageChanged: if (page === "pin") pin.take(); else keys.forceActiveFocus()
    Connections {
        target: bridge
        function onValueChanged(key: string, value: var) { if (key === "message") win.hear(JSON.parse(value)) }
    }
    Timer { id: leave; onTriggered: Qt.quit() }

    Backdrop {
        anchors.fill: parent; dark: theme.dark
        DragHandler { target: null; onActiveChanged: if (active) win.startSystemMove() }
    }
    Rectangle { anchors.fill: parent; color: "transparent"; border.color: theme.line }
    Item {
        id: keys
        focus: true
        Keys.onReturnPressed: win.submit()
        Keys.onEnterPressed: win.submit()
        Keys.onEscapePressed: win.cancel()
        Keys.onUpPressed: if (win.page === "choose" && win.current > 0) win.current--
        Keys.onDownPressed: if (win.page === "choose" && win.current < win.accounts.length - 1) win.current++
    }

    Label { look: theme; x: 24; y: 18; font.pixelSize: 12; color: theme.dim; text: "PinGuin" }
    Label {
        look: theme
        anchors { right: parent.right; rightMargin: 12; top: parent.top; topMargin: 8 }
        width: 28; horizontalAlignment: Text.AlignHCenter; text: "×"; font.pixelSize: 22; color: theme.dim
        Accessible.role: Accessible.Button
        Accessible.name: theme.say("Close", "Kapat")
        TapHandler { onTapped: Qt.quit() }
    }
    Art {
        x: 32; y: 84; dark: theme.dark
        mood: win.page === "done" ? "open" : win.page === "problem" ? "problem" : "closed"
    }

    Item {
        id: panel
        x: 316; y: 44; width: 344; height: 270
        Label {
            look: theme; width: parent.width; font.pixelSize: 21; font.bold: true
            text: win.page === "choose" ? theme.say("Choose a passkey", "Passkey seç")
                : win.page === "problem" ? theme.say("That did not work", "Olmadı")
                : win.page === "done" ? (win.create ? (win.ssh ? theme.say("SSH key saved", "SSH anahtarı kaydedildi") : theme.say("Passkey saved", "Passkey kaydedildi"))
                    : win.ssh ? theme.say("Signed", "İmzalandı") : theme.say("Welcome!", "Merhaba!"))
                : win.ssh ? (win.create ? theme.say("Create an SSH key", "SSH anahtarı oluştur") : theme.say("Use your SSH key", "SSH anahtarını kullan"))
                : win.create ? theme.say("Create a passkey", "Passkey oluştur")
                : theme.say("Sign in with a passkey", "Passkey ile giriş yap")
        }

        Item {
            visible: win.page !== "choose" && win.site !== ""; y: 42; width: parent.width; height: 44
            // First what the browser vouches for. The end of the address is what tells
            // websites apart. The website chose the name below it.
            Label { look: theme; width: parent.width; font.bold: true; elide: Text.ElideLeft; text: win.site === "ssh:" ? "ssh" : win.site }
            Label {
                look: theme; y: 21; width: parent.width; color: theme.dim
                text: win.ssh ? theme.say("For a server or for signing", "Sunucuya giriş veya imza için") : win.account.name || win.account.display
            }
        }

        PinField {
            id: pin
            visible: win.page === "pin" || win.page === "checking"
            enabled: win.page === "pin"
            look: theme; y: 112; width: parent.width; wrong: win.note !== ""
            label: theme.say("This computer's PIN", "Bu bilgisayarın PIN'i")
            onEdited: win.note = ""; onAccepted: win.submit(); onCancelled: win.cancel()
        }
        Label {
            visible: pin.visible
            look: theme; y: 184; width: parent.width; wrapMode: Text.WordWrap
            color: win.page === "checking" ? theme.dim : theme.bad
            text: win.page === "checking" ? theme.say("Checking…", "Kontrol ediliyor…") : win.note
        }
        Link {
            visible: win.page === "pin" && win.accounts.length > 1
            look: theme; y: 222
            text: theme.say("Choose another passkey", "Başka bir passkey seç")
            onClicked: win.page = "choose"
        }

        Label {
            visible: win.page === "problem"
            look: theme; y: win.site ? 106 : 50; width: parent.width; wrapMode: Text.WordWrap; lineHeight: 1.15; text: win.problem
        }

        ListView {
            visible: win.page === "choose"; y: 42; width: parent.width; height: 222; spacing: 4; clip: true
            model: win.accounts; currentIndex: win.current
            delegate: Rectangle {
                id: row
                required property int index
                required property var modelData
                readonly property bool chosen: index === win.current
                width: ListView.view.width; height: 52; radius: 5
                color: chosen ? Qt.alpha(theme.blue, 0.16) : Qt.alpha(theme.field, 0.6)
                border.width: chosen ? 2 : 1; border.color: chosen ? theme.blue : theme.line
                Label { look: theme; x: 14; y: 7; width: parent.width - 28; text: row.modelData.name || row.modelData.display }
                Label { look: theme; x: 14; y: 28; width: parent.width - 28; text: row.modelData.display; font.pixelSize: 12; color: theme.dim }
                TapHandler { onTapped: { win.current = row.index; win.page = "pin" } }
            }
        }
    }

    Row {
        anchors { right: parent.right; rightMargin: 40; bottom: parent.bottom; bottomMargin: 32 }
        spacing: 12
        Btn {
            look: theme; visible: win.page !== "done" && win.page !== "problem"
            text: win.page === "choose" ? theme.say("Back", "Geri") : theme.say("Cancel", "Vazgeç")
            onClicked: win.cancel()
        }
        Btn {
            look: theme; primary: true; enabled: win.page !== "checking" && (win.page !== "pin" || pin.complete)
            text: win.page === "choose" ? theme.say("Continue", "Devam")
                : win.page === "done" || win.page === "problem" ? theme.say("OK", "Tamam")
                : win.create ? theme.say("Save", "Kaydet") : (win.ssh ? theme.say("Allow", "Onayla") : theme.say("Sign in", "Giriş yap"))
            onClicked: win.submit()
        }
    }
}
