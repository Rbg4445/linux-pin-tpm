// SPDX-License-Identifier: MIT OR Apache-2.0
// Everything that can be set, in sections; right after installing, a guide to the
// first PIN instead.
// `bridge.message` holds what `linux-pin-tpm settings` says, as JSON;
// `bridge.answer` goes back to it.
import QtQuick
import QtQuick.Window

Window {
    id: win

    property string page: "" // welcome, home, change, first, waiting, forgot, forget
    property string section: "pin" // of the page "home": pin, admin, uses, passkeys, safety, look, about
    property var state: ({ pin: "unknown", left: 0, second: "unknown", secondLeft: 0, uses: [], switches: false, gnome: false, uid: 0, guide: false, version: "", passkeys: [] })
    property string busy // the place that is being turned on or off, or another wish
    property var chosen: ({ id: "", site: "", name: "" }) // the passkey to delete
    property var findings: null // what the check said, one text for each point
    property var newest: null // the release that is newer than this one, "" if none is, "?" if not known
    property string note
    property bool good: false
    readonly property bool guide: state.guide
    // Set up for websites only; this computer does not ask for the PIN.
    readonly property bool sitesOnly: state.uses.length === 1 && state.uses[0] === "passkey"
    // The pages to set, change and delete a PIN are about the administrator PIN.
    readonly property bool second: !guide && section === "admin"
    readonly property bool needsOld: shown === "change" || (shown === "first" && second)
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
        if (needsOld) oldPin.take(); else if (form) newPin.take(); else keys.forceActiveFocus()
    }
    readonly property bool ready: (!needsOld || oldPin.complete) && newPin.complete && again.complete
    function submit() {
        if (!form || !ready) return
        if (newPin.text !== again.text) {
            fail(theme.say("The two new PINs differ.", "Yeni PIN'ler aynı değil."), again)
            return
        }
        const text = (second ? "admin-" : "") + page + " " + (needsOld ? oldPin.text + " " : "") + newPin.text
        returnTo = page
        note = ""
        page = "waiting"
        bridge.answer = text
    }
    property string returnTo
    function show(name: string) {
        section = name
        open("home")
        if (name === "safety" && findings === null) check()
    }
    function check() {
        if (busy !== "") return
        busy = "check"
        bridge.answer = theme.turkish ? "check tr" : "check en"
    }
    function look() {
        if (busy !== "") return
        busy = "update"
        bridge.answer = "update"
    }
    // One of: reset, remove, admin-reset, admin-remove, forget.
    function wish(name: string) {
        if (busy !== "") return
        note = ""
        busy = name
        bridge.answer = name === "forget" ? "forget " + chosen.id : name
    }
    function granted(result: string) {
        const what = busy
        busy = ""
        if (result === "ok") open("home")
        good = result === "ok"
        note = result === "cancelled" ? theme.say("Not allowed, so nothing was changed.", "İzin verilmedi, hiçbir şey değişmedi.")
            : !good ? theme.say("That did not work. Nothing was changed.", "Olmadı. Hiçbir şey değişmedi.")
            : what === "admin-reset" ? theme.say("You can use your administrator PIN again.", "Yönetici PIN'ini yeniden kullanabilirsin.")
            : what === "admin-remove" ? theme.say("Deleted. The normal PIN also works for sudo again.", "Silindi. sudo'da yine normal PIN geçerli.")
            : what === "reset" ? theme.say("You can use your PIN again.", "PIN'ini yeniden kullanabilirsin.")
            : what === "remove" ? theme.say("Your PIN is deleted. Your password works as always.", "PIN'in silindi. Şifren her zamanki gibi çalışıyor.")
            : theme.say("Deleted here. Remove it from your account on the website too.", "Buradan silindi. Sitedeki hesabından da kaldır.")
    }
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
        if (message.update !== undefined) {
            busy = ""
            newest = message.update
            return
        }
        if (message.check) {
            busy = ""
            findings = message.check
            return
        }
        if (["reset", "remove", "admin-reset", "admin-remove", "forget"].includes(busy)) { granted(message.result); return }
        if (busy !== "") { flipped(message.result); return }
        const left = message.left
        const problem = {
            wrong: theme.say((returnTo === "first" ? "The normal PIN is wrong. " : "The current PIN is wrong. ") + left + (left === 1 ? " attempt left." : " attempts left."),
                       (returnTo === "first" ? "Normal PIN yanlış. " : "Şu anki PIN yanlış. ") + left + " deneme hakkın kaldı."),
            same: theme.say("It must differ from your normal PIN.", "Normal PIN'inden farklı olmalı."),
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
            note = guide ? "" : second ? theme.say("sudo and administrator windows now ask for it.", "sudo ve yönetici pencereleri artık bunu ister.")
                : theme.say("Your new PIN works from now on.", "Yeni PIN'in artık geçerli.")
        } else if (message.result === "wrong") {
            page = returnTo
            fail(problem, oldPin)
        } else if (message.result === "weak" || message.result === "same") {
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
        Keys.onEscapePressed: {
            if (win.busy !== "" || win.page === "waiting") return
            if (win.page === "forgot" || win.page === "forget") win.open("home"); else Qt.quit()
        }
    }

    Backdrop { anchors.fill: parent; dark: theme.dark }
    Art {
        x: win.guide ? 44 : -15; y: win.guide ? 118 : 306; scale: win.guide ? 1 : 0.62; dark: theme.dark
        mood: win.state.pin === "set" ? "open" : win.state.pin === "blocked" || win.state.pin === "unknown" ? "problem" : win.page === "welcome" ? "open" : "closed"
    }

    Rectangle { visible: !win.guide; x: 214; width: 1; height: parent.height; color: theme.line; opacity: 0.6 }
    Column {
        visible: !win.guide
        enabled: win.busy === "" && win.page !== "waiting"
        x: 14; y: 30; width: 186; spacing: 3
        Repeater {
            model: [
                ["pin", "PIN"],
                ["admin", theme.say("Administrator PIN", "Yönetici PIN'i")],
                ["uses", theme.say("Where it works", "Geçerli yerler")],
                ["passkeys", theme.say("Passkeys", "Passkey'ler")],
                ["safety", theme.say("Security check", "Güvenlik denetimi")],
                ["look", theme.say("Look and messages", "Görünüm ve bildirim")],
                ["about", theme.say("About", "Hakkında")]
            ]
            Rectangle {
                id: entry
                required property var modelData
                readonly property bool on: modelData[0] === win.section
                width: parent.width; height: 34; radius: 6
                color: on ? Qt.alpha(theme.blue, theme.dark ? 0.35 : 0.14) : hovered.hovered ? Qt.alpha(theme.ink, 0.06) : "transparent"
                border.width: activeFocus ? 2 : 0; border.color: theme.ink
                activeFocusOnTab: true
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData[1]
                Accessible.onPressAction: win.show(modelData[0])
                Keys.onSpacePressed: win.show(modelData[0])
                Keys.onReturnPressed: win.show(modelData[0])
                Label { look: theme; x: 14; width: parent.width - 20; anchors.verticalCenter: parent.verticalCenter; font.bold: entry.on; text: entry.modelData[1] }
                TapHandler { onTapped: win.show(entry.modelData[0]) }
                HoverHandler { id: hovered; cursorShape: Qt.PointingHandCursor }
            }
        }
    }

    readonly property var words: ({
        uses: [theme.say("Where the PIN works", "PIN'in geçerli olduğu yerler"),
               theme.say("The password of this computer keeps working, on or off.", "Bu bilgisayarın şifresi her durumda çalışmaya devam eder.")],
        passkeys: [theme.say("Your passkeys", "Passkey'lerin"),
                   theme.say("Websites and servers you sign in to with the PIN.", "PIN ile girdiğin siteler ve sunucular.")],
        safety: [theme.say("Security check", "Güvenlik denetimi"),
                 theme.say("Looks for what weakens the PIN. Changes nothing, cannot find malware.",
                          "PIN'i zayıflatan şeyleri arar. Hiçbir şeyi değiştirmez, kötü yazılım bulamaz.")],
        look: [theme.say("Look and messages", "Görünüm ve bildirim"),
               theme.say("Only for your account.", "Yalnızca senin hesabın için.")],
        about: ["PinGuin " + state.version,
                theme.say("Experimental. Keep your password in a safe place.", "Deneysel. Şifreni güvenli bir yerde sakla.")],
        forget: [theme.say("Delete this passkey?", "Bu passkey silinsin mi?"),
                 theme.say("This cannot be undone.", "Bu geri alınamaz.")],
        welcome: [sitesOnly ? theme.say("Sign in to websites with a PIN", "Sitelere PIN ile gir")
                            : theme.say("Use a PIN on this computer", "Bu bilgisayarda PIN kullan"), ""],
        admin: [theme.say("Administrator PIN", "Yönetici PIN'i"),
                state.second === "set" ? theme.say("On. Attempts left: " + state.secondLeft, "Açık. Kalan deneme hakkı: " + state.secondLeft)
                : state.second === "blocked" ? theme.say("Blocked for now after wrong PINs. Use your password.", "Yanlış PIN'ler yüzünden şimdilik engelli. Şifreni kullan.")
                : theme.say("A second PIN, only for sudo and administrator windows.", "Yalnızca sudo ve yönetici pencereleri için ikinci bir PIN.")],
        first: second ? [theme.say("Choose an administrator PIN", "Yönetici PIN'ini belirle"),
                         theme.say("It must differ from your normal PIN.", "Normal PIN'inden farklı olmalı.")]
            : [theme.say("Choose your PIN", "PIN'ini belirle"),
                theme.say("It works only on this computer.", "Yalnızca bu bilgisayarda geçerlidir.")],
        change: second ? [theme.say("Change the administrator PIN", "Yönetici PIN'ini değiştir"), theme.say("Your normal PIN stays as it is.", "Normal PIN'in aynı kalır.")]
            : [theme.say("Change your PIN", "PIN'ini değiştir"), theme.say("Your passkeys keep working.", "Passkey'lerin çalışmaya devam eder.")],
        forgot: second ? [theme.say("Delete the administrator PIN?", "Yönetici PIN'i silinsin mi?"), theme.say("You can set a new one at any time.", "İstediğin zaman yenisini belirleyebilirsin.")]
            : [theme.say("Delete your PIN?", "PIN'in silinsin mi?"),
                 theme.say("This cannot be undone. A forgotten PIN cannot be recovered either.",
                          "Bu geri alınamaz. Unutulan bir PIN de kurtarılamaz.")],
        set: [guide ? theme.say("Your PIN is ready", "PIN'in hazır") : theme.say("Your PIN is on", "PIN'in açık"),
              state.left === 5 ? theme.say("Checked by the TPM chip in this computer.", "Bu bilgisayardaki TPM çipi denetliyor.")
                               : theme.say("Attempts left: " + state.left, "Kalan deneme hakkı: " + state.left)],
        blocked: [theme.say("Your PIN is blocked for now", "PIN'in şimdilik engelli"),
                  theme.say("Too many wrong PINs. Use your password for now.", "Çok fazla yanlış PIN girildi. Şimdilik şifreni kullan.")],
        none: [theme.say("No PIN yet", "Henüz PIN yok"),
               theme.say("Your password works as always.", "Şifren her zamanki gibi çalışıyor.")],
        unknown: [theme.say("The PIN service does not answer", "PIN servisi yanıt vermiyor"),
                  theme.say("Your password still works.", "Şifren çalışmaya devam ediyor.")]
    })[shown !== "home" && shown !== "" ? shown : guide || section === "pin" ? state.pin : section]

    Item {
        id: panel
        x: win.guide ? 348 : 250; y: 44; width: win.guide ? 384 : 482; height: 372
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

        // The sections.
        Column {
            visible: win.page === "home" && !win.guide && win.section === "pin"
            y: 84; width: parent.width
            Setting {
                look: theme; visible: win.state.pin === "set"
                name: theme.say("Change PIN", "PIN'i değiştir"); about: theme.say("12 random digits are the safest.", "En güvenlisi 12 rastgele rakamdır.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Change", "Değiştir"); onClicked: win.open("change") }
            }
            Setting {
                look: theme; visible: win.state.pin === "blocked" || (win.state.pin === "set" && win.state.left < 5)
                name: theme.say("Allow all attempts again", "Denemelere yeniden izin ver"); about: theme.say("You confirm it as administrator.", "Yönetici olarak onaylarsın.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Allow", "İzin ver"); onClicked: win.wish("reset") }
            }
            Setting {
                look: theme; visible: win.state.pin === "set" || win.state.pin === "blocked"
                name: theme.say("Delete PIN", "PIN'i sil"); about: theme.say("If you forgot it, or no longer want it.", "Unuttuysan ya da artık istemiyorsan.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Delete…", "Sil…"); onClicked: win.open("forgot") }
            }
            Label {
                look: theme; width: parent.width; topPadding: 16; wrapMode: Text.WordWrap; font.pixelSize: 13; color: theme.dim
                text: theme.say("5 wrong PINs in a row block the PIN for 5 minutes, then for longer each time. Your password is never blocked by that.",
                               "Art arda 5 yanlış PIN, PIN'i 5 dakika engeller, her seferinde süre uzar. Şifren bundan hiç etkilenmez.")
            }
        }

        Column {
            visible: win.page === "home" && win.second
            y: 84; width: parent.width
            Setting {
                look: theme; visible: win.state.second === "set"
                name: theme.say("Change administrator PIN", "Yönetici PIN'ini değiştir"); about: theme.say("Choose one unlike your normal PIN.", "Normal PIN'ine benzemeyen bir PIN seç.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Change", "Değiştir"); onClicked: win.open("change") }
            }
            Setting {
                look: theme; visible: win.state.second === "blocked" || (win.state.second === "set" && win.state.secondLeft < 5)
                name: theme.say("Allow all attempts again", "Denemelere yeniden izin ver"); about: theme.say("You confirm it with your password.", "Şifrenle onaylarsın.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Allow", "İzin ver"); onClicked: win.wish("admin-reset") }
            }
            Setting {
                look: theme; visible: win.state.second === "set" || win.state.second === "blocked"
                name: theme.say("Delete administrator PIN", "Yönetici PIN'ini sil"); about: theme.say("The normal PIN then counts everywhere again.", "O zaman normal PIN yine her yerde geçerli olur.")
                Btn { look: theme; enabled: win.busy === ""; text: theme.say("Delete…", "Sil…"); onClicked: win.open("forgot") }
            }
            Label {
                visible: win.state.second !== "set" || win.state.secondLeft === 5
                look: theme; width: parent.width; topPadding: win.state.second === "none" ? 0 : 16; wrapMode: Text.WordWrap; lineHeight: 1.1
                text: win.state.second === "unknown" ? theme.say("The PIN service does not answer, or is older than this window.", "PIN servisi yanıt vermiyor ya da bu pencereden eski.")
                    : win.state.pin === "none" ? theme.say("Set your normal PIN first.", "Önce normal PIN'ini belirle.")
                    : win.state.second === "none"
                    ? theme.say("Once it is set, your normal PIN only opens the lock screen and your passkeys. Someone who sees you type it there cannot become administrator with it.",
                               "Belirleyince normal PIN'in yalnızca kilit ekranını ve passkey'lerini açar. Onu orada yazarken gören biri bununla yönetici olamaz.")
                    : theme.say("Your normal PIN opens the lock screen and your passkeys, and nothing more. Someone who sees you type it there cannot become administrator with it.",
                               "Normal PIN'in kilit ekranını ve passkey'lerini açar, fazlasını açmaz. Onu orada yazarken gören biri bununla yönetici olamaz.")
            }
            Label {
                look: theme; width: parent.width; topPadding: 12; wrapMode: Text.WordWrap; font.pixelSize: 13; color: theme.dim
                visible: !win.state.uses.includes("sudo") && !win.state.uses.includes("admin")
                text: theme.say("It matters once sudo or administrator windows take a PIN. You turn that on under \"Where it works\".",
                               "sudo ya da yönetici pencereleri PIN kabul edince işe yarar. Onu \"Geçerli yerler\" bölümünden açarsın.")
            }
        }

        ListView {
            id: keyList
            visible: win.page === "home" && !win.guide && win.section === "passkeys"
            y: 76; width: parent.width; height: 246; clip: true; boundsBehavior: Flickable.StopAtBounds
            model: win.state.passkeys ?? []
            delegate: Setting {
                required property var modelData
                look: theme; width: ListView.view.width - (keyList.contentHeight > keyList.height ? 16 : 0); height: 54
                name: modelData.site; about: modelData.name
                Btn {
                    look: theme; text: theme.say("Delete…", "Sil…")
                    onActiveFocusChanged: if (activeFocus) keyList.positionViewAtIndex(index, ListView.Contain)
                    onClicked: { win.chosen = modelData; win.open("forget") }
                }
                required property int index
            }
            Label {
                look: theme; visible: keyList.count === 0; y: 12; width: parent.width; wrapMode: Text.WordWrap; color: theme.dim
                text: win.state.passkeys === null ? theme.say("The list cannot be read.", "Liste okunamıyor.")
                    : theme.say("None yet. Choose \"security key\" when a website offers you a passkey.",
                               "Henüz yok. Bir site passkey önerdiğinde \"güvenlik anahtarı\"nı seç.")
            }
            Rectangle {
                visible: keyList.contentHeight > keyList.height; z: 1
                x: parent.width - 4; width: 4; radius: 2; color: theme.dim; opacity: 0.5
                y: keyList.visibleArea.yPosition * keyList.height; height: keyList.visibleArea.heightRatio * keyList.height
            }
        }

        Flickable {
            visible: win.page === "home" && !win.guide && win.section === "safety"
            y: 84; width: parent.width; height: 288; clip: true; boundsBehavior: Flickable.StopAtBounds
            contentHeight: points.height
            Column {
                id: points
                width: parent.width; spacing: 12
                Label {
                    look: theme; width: parent.width; wrapMode: Text.WordWrap; font.bold: true
                    readonly property int problems: (win.findings ?? []).filter(f => f.startsWith("!")).length
                    color: win.busy === "check" || win.findings === null ? theme.dim : win.findings.length === 0 ? theme.bad : problems ? theme.warn : theme.good
                    text: win.busy === "check" || win.findings === null ? theme.say("Please wait…", "Bekle…")
                        : win.findings.length === 0 ? theme.say("The check could not run.", "Denetim çalıştırılamadı.")
                        : problems === 0 ? theme.say("Nothing found.", "Bir sorun bulunmadı.")
                        : theme.say(problems + (problems === 1 ? " point" : " points") + " for you to decide on", "Karar vermen gereken " + problems + " nokta var")
                }
                Repeater {
                    model: win.busy === "check" ? [] : win.findings ?? []
                    Row {
                        id: point
                        required property string modelData
                        readonly property bool bad: modelData.startsWith("!")
                        width: points.width; spacing: 10
                        Label { look: theme; width: 14; font.bold: true; color: point.bad ? theme.warn : theme.good; text: point.bad ? "!" : "✓" }
                        Label {
                            look: theme; width: parent.width - 24; wrapMode: Text.Wrap; font.pixelSize: 13; lineHeight: 1.1
                            text: point.modelData.slice(2, 3).toLocaleUpperCase(Qt.locale(theme.turkish ? "tr_TR" : "en_US")) + point.modelData.slice(3) + "."
                        }
                    }
                }
            }
        }

        Column {
            visible: win.page === "home" && !win.guide && win.section === "look"
            y: 76; width: parent.width
            Setting {
                look: theme; name: theme.say("Colours", "Renkler")
                Choice {
                    look: theme; name: theme.say("Colours", "Renkler"); value: choices.theme
                    options: [["system", theme.say("System", "Sistem")], ["light", theme.say("Light", "Açık")], ["dark", theme.say("Dark", "Koyu")]]
                    onChosen: value => choices.theme = value
                }
            }
            Setting {
                look: theme; name: theme.say("Language", "Dil"); about: theme.say("The lock screen follows the system", "Kilit ekranı sistemin dilini izler")
                Choice {
                    look: theme; name: theme.say("Language", "Dil"); value: choices.language
                    options: [["system", theme.say("System", "Sistem")], ["en", "English"], ["tr", "Türkçe"]]
                    onChosen: value => { choices.language = value; win.findings = null }
                }
            }
            Setting {
                look: theme; name: theme.say("Size", "Boyut"); about: theme.say("From the next window on", "Sonraki pencereden itibaren")
                Choice {
                    look: theme; name: theme.say("Size", "Boyut"); value: choices.size
                    options: [["normal", theme.say("Normal", "Normal")], ["large", theme.say("Large", "Büyük")]]
                    onChosen: value => choices.size = value
                }
            }
            Setting {
                look: theme; name: theme.say("Messages about wrong PINs", "Yanlış PIN bildirimi")
                about: theme.say("Tells you when someone else may have tried", "Başkası denemiş olabilirse haber verir")
                Toggle {
                    look: theme; name: theme.say("Messages about wrong PINs", "Yanlış PIN bildirimi"); on: choices.messages !== "off"
                    onClicked: choices.messages = on ? "off" : "on"
                }
            }
            Setting {
                look: theme; name: theme.say("Close the PIN window at once", "PIN penceresini hemen kapat")
                about: theme.say("After signing in to a website", "Bir siteye girdikten sonra")
                Toggle {
                    look: theme; name: theme.say("Close the PIN window at once", "PIN penceresini hemen kapat"); on: choices.leave === "fast"
                    onClicked: choices.leave = on ? "slow" : "fast"
                }
            }
        }

        Column {
            visible: win.page === "home" && !win.guide && win.section === "about"
            y: 76; width: parent.width
            Setting {
                look: theme
                readonly property bool found: !["", "?", null].includes(win.newest)
                name: win.busy === "update" ? theme.say("Please wait…", "Bekle…")
                    : found ? theme.say("PinGuin " + win.newest + " is out", "PinGuin " + win.newest + " çıktı")
                    : win.newest === "" ? theme.say("This is the newest version", "En yeni sürüm bu")
                    : win.newest === "?" ? theme.say("GitHub could not be asked", "GitHub'a sorulamadı") : theme.say("New versions", "Yeni sürümler")
                about: found ? theme.say("The page says how to update.", "Nasıl güncelleneceği sayfada yazıyor.") : "github.com/Rbg4445/linux-pin-tpm"
                Btn {
                    look: theme; enabled: win.busy === ""
                    text: parent.parent.found ? theme.say("Open", "Aç") : theme.say("Look", "Bak")
                    onClicked: parent.parent.found ? Qt.openUrlExternally("https://github.com/Rbg4445/linux-pin-tpm/releases/latest") : win.look()
                }
            }
            Setting {
                look: theme; name: theme.say("Tell me about new versions", "Yeni sürüm çıkınca haber ver")
                about: theme.say("Asks GitHub once a day. Installs nothing.", "Günde bir kez GitHub'a sorar. Hiçbir şey kurmaz.")
                Toggle {
                    look: theme; name: theme.say("Tell me about new versions", "Yeni sürüm çıkınca haber ver"); on: choices.updates !== "off"
                    onClicked: choices.updates = on ? "off" : "on"
                }
            }
            Setting {
                look: theme; name: theme.say("What the PIN protects, and what not", "PIN neyi korur, neyi korumaz"); about: "SECURITY.md"
                Btn {
                    look: theme; text: theme.say("Read", "Oku")
                    onClicked: Qt.openUrlExternally("https://github.com/Rbg4445/linux-pin-tpm/blob/main/" + (theme.turkish ? "SECURITY.tr.md" : "SECURITY.md"))
                }
            }
            Setting {
                look: theme; name: theme.say("Something does not work?", "Bir şey çalışmıyor mu?"); about: theme.say("Describe it on GitHub", "GitHub'da anlat")
                Btn { look: theme; text: theme.say("Report", "Bildir"); onClicked: Qt.openUrlExternally("https://github.com/Rbg4445/linux-pin-tpm/issues/new/choose") }
            }
            Label {
                look: theme; width: parent.width; topPadding: 16; bottomPadding: 8; wrapMode: Text.WordWrap; font.pixelSize: 13; color: theme.dim
                text: theme.say("This prints what a report needs, without names or PINs:", "Bu komut bildirim için gerekenleri yazar, isim ve PIN içermez:")
            }
            Code { look: theme; width: parent.width; text: "linux-pin-tpm-setup report" }
        }

        Column {
            visible: win.page === "forget"
            y: 84; width: parent.width; spacing: 16
            Label { look: theme; width: parent.width; font.pixelSize: 17; font.bold: true; text: win.chosen.site }
            Label { look: theme; width: parent.width; visible: text !== ""; color: theme.dim; text: win.chosen.name }
            Label {
                look: theme; width: parent.width; wrapMode: Text.WordWrap; color: theme.warn; font.bold: true
                text: theme.say("You can no longer sign in there with this PIN. First make sure you can get in another way.",
                               "Oraya artık bu PIN ile giremezsin. Önce başka bir yolla girebildiğinden emin ol.")
            }
        }

        // Below whatever the section shows.
        Label {
            visible: !win.guide && ["pin", "admin", "passkeys"].includes(win.section) && ["home", "forget", "forgot"].includes(win.page)
            look: theme; y: 332; width: parent.width; wrapMode: Text.WordWrap; font.bold: true
            color: win.busy !== "" ? theme.dim : win.good ? theme.good : theme.bad
            text: win.busy === "forget" ? "" : win.busy !== "" ? theme.say("Confirm in the window that opens.", "Açılan pencerede onayla.") : win.note
        }

        Item {
            visible: win.page === "home" && (win.guide || win.section === "uses")
            y: win.guide ? 76 : 62; width: parent.width; height: 296
            Label { visible: win.guide; look: theme; font.pixelSize: 13; color: theme.dim; text: theme.say("Where the PIN works", "PIN'in geçerli olduğu yerler") }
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
                    : win.state.switches && !win.guide ? ""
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
                look: theme; width: parent.width; visible: win.needsOld
                label: win.shown === "first" ? theme.say("Your normal PIN", "Normal PIN'in") : theme.say("Current PIN", "Şu anki PIN")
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
            y: 92; width: parent.width; spacing: 16
            Label {
                visible: !win.second
                look: theme; width: parent.width; wrapMode: Text.WordWrap; color: theme.warn; font.bold: true
                text: theme.say("Passkeys on this computer stop working for good. First make sure you can sign in to those websites another way.",
                               "Bu bilgisayardaki passkey'ler kalıcı olarak çalışmaz olur. Önce o sitelere başka bir yolla girebildiğinden emin ol.")
            }
            Label {
                look: theme; width: parent.width; wrapMode: Text.WordWrap
                text: win.second ? theme.say("After that the normal PIN counts for sudo and administrator windows again. You confirm this in the next window.",
                                             "Bundan sonra sudo ve yönetici pencerelerinde yine normal PIN geçerli olur. Bunu sonraki pencerede onaylarsın.")
                    : win.state.second === "set" || win.state.second === "blocked"
                    ? theme.say("The administrator PIN goes with it. You confirm this in the next window.", "Yönetici PIN'i de onunla birlikte silinir. Bunu sonraki pencerede onaylarsın.")
                    : theme.say("You confirm this in the next window. Afterwards you can choose a new PIN.", "Bunu sonraki pencerede onaylarsın. Ardından yeni bir PIN belirleyebilirsin.")
            }
        }
    }

    Row {
        anchors { right: parent.right; rightMargin: 48; bottom: parent.bottom; bottomMargin: 36 }
        spacing: 12
        Btn {
            look: theme; visible: win.form || win.page === "forgot" || win.page === "forget" || win.page === "welcome"
            enabled: win.busy === ""
            text: win.guide && win.form ? theme.say("Back", "Geri")
                : win.page === "welcome" ? theme.say("Not now", "Şimdi değil") : theme.say("Cancel", "Vazgeç")
            onClicked: if (win.page === "welcome") Qt.quit(); else win.back()
        }
        Btn {
            id: next
            readonly property string job: win.form || win.page === "waiting" ? "save"
                : win.page === "welcome" ? (win.state.pin === "none" ? "first" : "home")
                : win.page === "forgot" ? (win.second ? "admin-remove" : "remove") : win.page === "forget" ? "forget"
                : win.page !== "home" ? "" : !win.guide && win.section === "safety" ? "check"
                : win.second && win.state.second === "none" && win.state.pin === "set" ? "first"
                : !win.guide && (win.section !== "pin" || win.state.pin !== "none") ? "close" : win.guide && win.state.pin !== "none" ? "close"
                : win.state.pin === "none" ? "first" : "close"
            look: theme; primary: true; visible: job !== ""
            enabled: win.busy === "" && (job !== "save" || (win.form && win.ready))
            text: ({
                save: theme.say("Save", "Kaydet"), close: theme.say("OK", "Tamam"),
                first: win.page === "welcome" ? theme.say("Continue", "Devam") : theme.say("Set a PIN", "PIN belirle"),
                home: theme.say("Continue", "Devam"), check: theme.say("Check again", "Yeniden denetle"),
                remove: theme.say("Delete PIN", "PIN'i sil"), "admin-remove": theme.say("Delete PIN", "PIN'i sil"), forget: theme.say("Delete passkey", "Passkey'i sil")
            })[job] ?? ""
            onClicked: if (job === "save") win.submit(); else if (job === "close") Qt.quit()
                else if (job === "check") win.check(); else if (job === "remove" || job === "admin-remove" || job === "forget") win.wish(job); else win.open(job)
        }
    }
}
