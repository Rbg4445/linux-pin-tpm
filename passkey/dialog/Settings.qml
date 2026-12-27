// SPDX-License-Identifier: MIT OR Apache-2.0
// Shows the state of the PIN, changes it and turns its uses on and off; right
// after installing, as a guide.
// `bridge.message` holds what `linux-pin-tpm settings` says, as JSON;
// `bridge.answer` goes back to it.
import QtQuick
import QtQuick.Window

Window {
    id: win

    property string page: "" // welcome, home, change, first, waiting, forgot
    property var state: ({ pin: "unknown", left: 0, uses: [], switches: false, gnome: false, uid: 0, guide: false })
    property string busy // the place that is being turned on or off
    property string note
    property bool good: false
    readonly property bool guide: state.guide
    // Set up for websites only; this computer does not ask for the PIN.
    readonly property bool sitesOnly: state.uses.length === 1 && state.uses[0] === "passkey"
    readonly property bool form: page === "change" || page === "first"
    readonly property string shown: page === "waiting" ? returnTo : page

    width: 780; height: 500
    minimumWidth: width; maximumWidth: width; minimumHeight: height; maximumHeight: height
    title: guide ? theme.say("Set up PinGuin", "PinGuin kurulumu") : theme.say("PinGuin settings", "PinGuin ayarları")

    Look { id: theme }

    readonly property var places: [
        [state.gnome ? "gnome" : "kde", theme.say("Lock screen", "Kilit ekranı")],
        ["sudo", theme.say("sudo in the terminal", "Terminalde sudo")],
        ["admin", theme.say("Administrator windows", "Yönetici izni pencereleri")],
        ["passkey", theme.say("Passkeys in browsers", "Tarayıcıda passkey")]
    ]

    function open(name: string) {
        note = ""
        for (const field of [oldPin, newPin, again]) field.clear()
        page = name
        if (name === "change") oldPin.take(); else if (name === "first") newPin.take(); else keys.forceActiveFocus()
    }
    readonly property bool ready: (page === "first" || oldPin.complete) && newPin.complete && again.complete
    function submit() {
        if (!form || !ready) return
        if (newPin.text !== again.text) {
            fail(theme.say("The two new PINs differ.", "Yeni PIN'ler aynı değil."), again)
            return
        }
        const text = page === "first" ? "first " + newPin.text : "change " + oldPin.text + " " + newPin.text
        returnTo = page
        note = ""
        page = "waiting"
        bridge.answer = text
    }
    property string returnTo
    function flip(place: string) {
        if (busy !== "") return
        note = ""
        busy = place
        bridge.answer = (state.uses.includes(place) ? "off " : "on ") + place
    }
    function flipped(result: string) {
        const place = busy, on = state.uses.includes(place)
        busy = ""
        good = result === "ok"
        note = result === "cancelled" ? theme.say("Not allowed, so nothing was changed.", "İzin verilmedi, hiçbir şey değişmedi.")
            : !good ? theme.say("That did not work. If PinGuin was set up only for websites, run ./setup.sh install first.",
                               "Olmadı. PinGuin yalnızca siteler için kurulduysa önce ./setup.sh install çalıştır.")
            : on && (place === "kde" || place === "passkey") ? theme.say("On. Log out and in again to see it.", "Açıldı. Görmek için oturumu kapatıp yeniden aç.")
            : on ? theme.say("On from now on.", "Açıldı, hemen geçerli.")
            : place === "passkey" ? theme.say("Off. Your passkeys are kept.", "Kapatıldı. Passkey'lerin silinmedi.")
            : theme.say("Off. Only your password works there.", "Kapatıldı. Orada yalnızca şifren geçerli.")
    }
    function back() { open(guide && page === "first" ? "welcome" : "home") }
    function fail(text: string, field: var) { good = false; note = text; field.clear(); field.take() }

    function hear(message: var) {
        if (message.state) {
            state = message.state
            if (page === "") open(state.guide ? "welcome" : "home")
            return
        }
        if (busy !== "") { flipped(message.result); return }
        const left = message.left
        const problem = {
            wrong: theme.say("The current PIN is wrong. " + left + (left === 1 ? " attempt left." : " attempts left."),
                       "Şu anki PIN yanlış. " + left + " deneme hakkın kaldı."),
            weak: theme.say("That PIN is too easy to guess, such as 123456 or a date.",
                      "Bu PIN kolay tahmin edilir. 123456 veya tarih gibi PIN'ler olmaz."),
            blocked: theme.say("Too many wrong PINs. Try again later.", "Çok fazla yanlış PIN girildi. Daha sonra yeniden dene."),
            tpm: theme.say("The TPM has changed. Set the PIN up again.", "TPM değişmiş. PIN'i baştan kurman gerekiyor."),
            cancelled: theme.say("Not allowed, so nothing was changed.", "İzin verilmedi, hiçbir şey değişmedi.")
        }[message.result] ?? (returnTo === "first" ? theme.say("That did not work. No PIN was set.", "Olmadı. PIN belirlenmedi.")
            : theme.say("That did not work. If the old PIN is refused now, try the new one.", "Olmadı. Eski PIN artık kabul edilmezse yenisini dene."))

        if (message.result === "ok") {
            open("home")
            good = true
            note = guide ? "" : theme.say("Your new PIN works from now on.", "Yeni PIN'in artık geçerli.")
        } else if (message.result === "wrong") {
            page = returnTo
            fail(problem, oldPin)
        } else if (message.result === "weak") {
            page = returnTo
            again.clear()
            fail(problem, newPin)
        } else {
            // Only the guide stays: without a PIN it has nothing else to show.
            open(guide && returnTo === "first" ? "first" : "home")
            good = false
            note = problem
        }
    }
    Connections {
        target: bridge
        function onValueChanged(key: string, value: var) { if (key === "message") win.hear(JSON.parse(value)) }
    }

    Item {
        id: keys
        focus: true
        Keys.onReturnPressed: if (win.page === "welcome") next.clicked()
        Keys.onEscapePressed: if (win.page === "forgot") win.open("home"); else if (win.page !== "waiting") Qt.quit()
    }

    Backdrop { anchors.fill: parent; dark: theme.dark }
    Art {
        x: 44; y: 118; dark: theme.dark
        mood: win.state.pin === "set" ? "open" : win.state.pin === "blocked" || win.state.pin === "unknown" ? "problem" : win.page === "welcome" ? "open" : "closed"
    }

    readonly property var words: ({
        welcome: [sitesOnly ? theme.say("Sign in to websites with a PIN", "Sitelere PIN ile gir")
                            : theme.say("Use a PIN on this computer", "Bu bilgisayarda PIN kullan"), ""],
        first: [theme.say("Choose your PIN", "PIN'ini belirle"),
                theme.say("It works only on this computer.", "Yalnızca bu bilgisayarda geçerlidir.")],
        change: [theme.say("Change your PIN", "PIN'ini değiştir"),
                 theme.say("Your passkeys keep working.", "Passkey'lerin çalışmaya devam eder.")],
        forgot: [theme.say("Forgot your PIN?", "PIN'ini mi unuttun?"),
                 theme.say("It cannot be shown or recovered, only deleted with your password.",
                          "Gösterilemez ve kurtarılamaz, yalnızca şifrenle silinebilir.")],
        set: [guide ? theme.say("Your PIN is ready", "PIN'in hazır") : theme.say("Your PIN is on", "PIN'in açık"),
              state.left === 5 ? theme.say("Checked by the TPM chip in this computer.", "Bu bilgisayardaki TPM çipi denetliyor.")
                               : theme.say("Attempts left: " + state.left, "Kalan deneme hakkı: " + state.left)],
        blocked: [theme.say("Your PIN is blocked for now", "PIN'in şimdilik engelli"),
                  theme.say("Too many wrong PINs. Use your password until then.", "Çok fazla yanlış PIN girildi. O zamana kadar şifreni kullan.")],
        none: [theme.say("No PIN yet", "Henüz PIN yok"),
               theme.say("Your password works as always.", "Şifren her zamanki gibi çalışıyor.")],
        unknown: [theme.say("The PIN service does not answer", "PIN servisi yanıt vermiyor"),
                  theme.say("Your password still works.", "Şifren çalışmaya devam ediyor.")]
    })[shown === "home" || shown === "" ? state.pin : shown]

    Item {
        id: panel
        x: 348; y: 44; width: 384; height: 372
        Label { look: theme; width: parent.width; font.pixelSize: 22; font.bold: true; text: win.words[0] }
        Label { look: theme; y: 34; width: parent.width; color: theme.dim; wrapMode: Text.WordWrap; text: win.words[1] }

        Column {
            visible: win.page === "welcome"
            y: 52; width: parent.width; spacing: 18
            Repeater {
                model: [
                    win.sitesOnly ? theme.say("Your browser asks for 6 to 12 digits instead of the website's password.",
                                              "Tarayıcın sitenin şifresi yerine 6-12 rakam sorar.")
                    : theme.say("Unlock the screen with 6 to 12 digits instead of your whole password.",
                             "Ekranın kilidini uzun şifren yerine 6-12 rakamla aç."),
                    theme.say("The PIN works only on this computer. Its TPM chip checks it and blocks guessing after 5 wrong tries.",
                             "PIN yalnızca bu bilgisayarda geçerlidir. TPM çipi denetler, 5 yanlış denemeden sonra engeller."),
                    win.sitesOnly ? theme.say("Logging in to this computer does not change. Keep another way to sign in to each website.",
                                              "Bilgisayara girişin değişmez. Her siteye başka bir giriş yolun da olsun.")
                    : theme.say("Your password keeps working everywhere, so you cannot lock yourself out.",
                             "Şifren her yerde çalışmaya devam eder, yani dışarıda kalmazsın."),
                    theme.say("This is an experimental project. Keep your password in a safe place.",
                             "Bu deneysel bir projedir. Şifreni güvenli bir yerde sakla.")
                ]
                Label {
                    required property string modelData
                    look: theme; width: panel.width; wrapMode: Text.WordWrap; lineHeight: 1.15; text: modelData
                }
            }
        }

        Item {
            visible: win.page === "home"
            y: 76; width: parent.width; height: 296
            Label { look: theme; font.pixelSize: 13; color: theme.dim; text: theme.say("Where the PIN works", "PIN'in geçerli olduğu yerler") }
            Column {
                y: 22; width: parent.width
                Repeater {
                    model: win.places
                    Item {
                        id: place
                        required property var modelData
                        readonly property bool on: win.state.uses.includes(modelData[0])
                        width: parent.width; height: 38
                        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: theme.line; opacity: 0.6 }
                        Label { look: theme; anchors.verticalCenter: parent.verticalCenter; text: place.modelData[1] }
                        Toggle {
                            look: theme; anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            visible: win.state.switches; enabled: win.busy === ""
                            name: place.modelData[1]; on: place.on
                            onClicked: win.flip(place.modelData[0])
                        }
                        Label {
                            look: theme; anchors { right: parent.right; rightMargin: win.state.switches ? 56 : 0; verticalCenter: parent.verticalCenter }
                            font.bold: place.on; color: place.on ? theme.good : theme.dim
                            text: place.on ? theme.say("On", "Açık") : theme.say("Off", "Kapalı")
                        }
                    }
                }
            }
            Label {
                look: theme; y: 186; width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: 13; color: theme.dim
                text: win.busy !== "" ? theme.say("Confirm in the window that opens.", "Açılan pencerede onayla.")
                    : win.state.switches ? theme.say("The password of this computer keeps working, on or off.", "Bu bilgisayarın şifresi her durumda çalışmaya devam eder.")
                    : theme.say("To turn one on or off, use PinGuin's setup program in a terminal.",
                               "Açıp kapatmak için terminalde PinGuin'in kurulum programını kullan.")
            }
            Label {
                look: theme; y: 236; width: parent.width; wrapMode: Text.WordWrap; text: win.note
                font.bold: true; color: win.good ? theme.good : theme.bad
            }
        }

        Column {
            visible: win.form || win.page === "waiting"
            enabled: win.form; opacity: enabled ? 1 : 0.55
            y: 72; width: parent.width; spacing: 14
            PinField {
                id: oldPin
                look: theme; width: parent.width; visible: win.shown === "change"; label: theme.say("Current PIN", "Şu anki PIN")
                onEdited: win.note = ""; onAccepted: win.submit(); onCancelled: win.back()
            }
            PinField {
                id: newPin
                look: theme; width: parent.width; label: theme.say("New PIN, 6 to 12 digits", "Yeni PIN, 6-12 rakam")
                onEdited: win.note = ""; onAccepted: win.submit(); onCancelled: win.back()
            }
            PinField {
                id: again
                look: theme; width: parent.width; label: theme.say("New PIN again", "Yeni PIN, tekrar")
                onEdited: win.note = ""; onAccepted: win.submit(); onCancelled: win.back()
            }
            Label {
                look: theme; width: parent.width; height: 60; wrapMode: Text.WordWrap; color: win.note ? theme.bad : theme.dim
                text: win.note ? win.note
                    : win.shown === "change" ? (win.page === "waiting" ? theme.say("Please wait…", "Bekle…") : "")
                    : win.page === "waiting" ? theme.say("Confirm with your password in the window that opens.", "Açılan pencerede şifrenle onayla.")
                    : theme.say("Next you confirm with your password, so that nobody else can set a PIN for you.",
                               "Sonra şifrenle onaylayacaksın. Böylece başkası senin adına PIN koyamaz.")
            }
        }

        Column {
            visible: win.page === "forgot"
            y: 92; width: parent.width; spacing: 18
            Label {
                look: theme; width: parent.width; wrapMode: Text.WordWrap; color: theme.warn; font.bold: true
                text: theme.say("Passkeys on this computer stop working for good. First make sure you can sign in to those websites another way.",
                               "Bu bilgisayardaki passkey'ler kalıcı olarak çalışmaz olur. Önce o sitelere başka bir yolla girebildiğinden emin ol.")
            }
            Label { look: theme; width: parent.width; wrapMode: Text.WordWrap; text: theme.say("Run this in a terminal, then open this window again:", "Terminalde çalıştır, sonra bu pencereyi yeniden aç:") }
            Rectangle {
                width: parent.width; height: 40; radius: 5; color: theme.field; border.color: theme.line
                TextInput {
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter; readOnly: true; selectByMouse: true
                    color: theme.ink; selectionColor: theme.blue; font.family: "monospace"; font.pixelSize: 13
                    text: "sudo linux-pin-tpm remove --uid " + win.state.uid
                }
            }
        }
    }

    Link {
        visible: win.page === "home" && !win.guide && (win.state.pin === "set" || win.state.pin === "blocked")
        look: theme; x: panel.x; y: 437; enabled: win.busy === ""
        text: theme.say("I forgot my PIN", "PIN'imi unuttum")
        onClicked: win.open("forgot")
    }
    Row {
        anchors { right: parent.right; rightMargin: 48; bottom: parent.bottom; bottomMargin: 36 }
        spacing: 12
        Btn {
            look: theme; visible: win.form || win.page === "forgot" || win.page === "welcome"
            text: win.page === "forgot" || (win.guide && win.form) ? theme.say("Back", "Geri")
                : win.page === "welcome" ? theme.say("Not now", "Şimdi değil") : theme.say("Cancel", "Vazgeç")
            onClicked: if (win.page === "welcome") Qt.quit(); else win.back()
        }
        Btn {
            id: next
            readonly property string job: win.form || win.page === "waiting" ? "save"
                : win.page === "welcome" ? (win.state.pin === "none" ? "first" : "home")
                : win.page !== "home" ? "" : win.guide && win.state.pin !== "none" ? "close"
                : ({ none: "first", set: "change" })[win.state.pin] ?? "close"
            look: theme; primary: true; visible: job !== ""
            enabled: win.busy === "" && (job !== "save" || (win.form && win.ready))
            text: ({
                save: theme.say("Save", "Kaydet"), close: theme.say("OK", "Tamam"),
                first: win.page === "welcome" ? theme.say("Continue", "Devam") : theme.say("Set a PIN", "PIN belirle"),
                home: theme.say("Continue", "Devam"), change: theme.say("Change PIN", "PIN'i değiştir")
            })[job] ?? ""
            onClicked: if (job === "save") win.submit(); else if (job === "close") Qt.quit(); else win.open(job)
        }
    }
}
