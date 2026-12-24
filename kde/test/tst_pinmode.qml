// SPDX-License-Identifier: MIT OR Apache-2.0

import QtQuick
import QtTest
import "../contents/lockscreen" as Pin

// Runs Plasma's real lock screen QML against a pretend greeter. No PAM, no
// screen locker, no TPM.
Item {
    id: harness

    width: 1280
    height: 800

    // What the greeter provides as context properties.
    property string kscreenlocker_userName: "Deneme"
    property string kscreenlocker_userImage: ""
    property Item wallpaper: Rectangle {
        parent: harness
        anchors.fill: parent
        z: -1
        gradient: Gradient {
            GradientStop { position: 0; color: "#27496d" }
            GradientStop { position: 1; color: "#0c1a2b" }
        }
    }
    property QtObject config: QtObject {
        property bool alwaysShowClock: true
        property bool hideClockWhenIdle: false
        property bool showMediaControls: false
    }

    // Behaves like PamAuthenticators with our module and pam_unix behind it.
    property QtObject authenticator: QtObject {
        id: auth

        property string promptForSecret
        property string prompt
        property string infoMessage
        property string errorMessage
        property int authenticatorTypes: 0
        property int authenticator: 0
        property bool pamTimeout: false
        property bool unlocked: false
        property bool hadPrompt: false

        signal failed(int kind)
        signal succeeded()
        signal noninteractiveError(int kind, var authenticator)

        // Test side.
        property bool usePin: true
        property bool tpmWorks: true
        property int left: 5
        property bool running: false
        property bool waiting: false
        property int unanswered: 0
        property var answers: []

        function ask(text: string) {
            hadPrompt = true;
            waiting = false;
            // The greeter signals every prompt, even one with the same text.
            if (promptForSecret === text) {
                promptForSecretChanged();
            } else {
                promptForSecret = text;
            }
            // Only from here on can it take an answer.
            waiting = true;
        }
        function complain(text: string) {
            if (errorMessage === text) {
                errorMessageChanged();
            } else {
                errorMessage = text;
            }
        }
        function startAuthenticating() {
            if (running || unlocked) {
                return;
            }
            running = true;
            if (startDelay > 0) {
                starter.start();
            } else {
                firstPrompt();
            }
        }
        property int startDelay: 0
        property Timer starter: Timer {
            interval: auth.startDelay
            onTriggered: auth.firstPrompt()
        }
        function firstPrompt() {
            if (usePin && left > 0) {
                ask("PIN (or password): ");
            } else {
                if (usePin) {
                    complain("PIN is blocked after too many wrong attempts. Use your password.");
                }
                ask("Password: ");
            }
        }
        function stopAuthenticating() {
            worker.stop();
            starter.stop();
            running = false;
            waiting = false;
        }
        function finish(ok: bool) {
            running = false;
            if (ok) {
                unlocked = true;
                succeeded();
            } else {
                failed(0);
            }
        }
        function respond(answer: string) {
            if (!waiting) {
                unanswered++;
                return;
            }
            waiting = false;
            answers.push(answer);
            worker.answer = answer;
            worker.start();
        }
        // PAM runs in another process, so nothing comes back at once.
        property Timer worker: Timer {
            property string answer

            interval: 20
            onTriggered: auth.pam(answer)
        }
        function pam(answer: string) {
            if (!promptForSecret.startsWith("PIN")) {
                finish(answer === "parola");
            } else if (/^[0-9]{6,12}$/.test(answer)) {
                if (!tpmWorks) {
                    complain("The PIN cannot be checked right now. Use your password.");
                    ask("Password: ");
                } else if (answer === "493817") {
                    finish(true);
                } else {
                    left--;
                    complain(["Wrong PIN. It is now blocked; use your password.", "Wrong PIN, 1 attempt left.",
                        "Wrong PIN, 2 attempts left."][left] ?? "Wrong PIN.");
                    ask("Password: ");
                }
            } else if (answer !== "") {
                finish(answer === "parola"); // try_first_pass
            } else {
                ask("Password: ");
            }
        }
    }

    Component {
        id: screen
        Pin.LockScreen {
            viewVisible: true
        }
    }

    TestCase {
        id: test

        name: "PinMode"
        when: windowShown

        property Item lock
        property Item box
        property Item toggle
        property Item hint

        function find(item, test) {
            if (test(item)) {
                return item;
            }
            for (const child of item.children) {
                const found = find(child, test);
                if (found) {
                    return found;
                }
            }
            return null;
        }

        function open(usePin) {
            auth.usePin = usePin;
            auth.startDelay = 0;
            auth.tpmWorks = true;
            auth.left = 5;
            auth.unanswered = 0;
            auth.answers = [];
            auth.unlocked = false;
            auth.running = false;
            auth.waiting = false;
            auth.promptForSecret = "";
            auth.errorMessage = "";
            lock = createTemporaryObject(screen, harness, { width: 1280, height: 800 });
            verify(lock);
            box = find(lock, i => i.mainPasswordBox !== undefined).mainPasswordBox;
            toggle = find(lock, i => i.objectName === "pinToggle");
            verify(toggle);
            hint = find(box, i => i.objectName === "pinHint");
            verify(hint);
            // Wakes it up. Twice, because a mouse left there by the last test
            // hides it again when it first notices it.
            keyClick(Qt.Key_Shift);
            wait(100);
            keyClick(Qt.Key_Shift);
            tryVerify(() => auth.waiting);
            // The greeter starts anew for each lock; here the field's shared
            // text (PasswordSync) would survive from the previous test.
            lock.clearPassword();
            wait(100);
            compare(box.text, "");
        }
        function type(text) {
            // Plasma disables the field while it shakes after a failure.
            tryVerify(() => box.activeFocus, 3000, "the field must be ready for typing");
            for (const c of text) {
                keyClick(c);
            }
        }
        function enter(text) {
            type(text);
            keyClick(Qt.Key_Return);
            wait(100);
        }
        function shot(name) {
            wait(900); // fades
            grabImage(harness).save(Qt.resolvedUrl("out/" + name + ".png").toString().replace("file://", ""));
        }
        function cleanup() {
            compare(auth.unanswered, 0, "an answer was sent when nobody asked");
        }

        function test_right_pin() {
            open(true);
            verify(hint.visible);
            verify(toggle.visible);
            shot("1-pin");
            type("4938");
            shot("2-yaziliyor");
            enter("17");
            verify(auth.unlocked);
        }
        function test_the_space_that_wakes_the_screen_is_not_part_of_the_pin() {
            open(true);
            mouseMove(lock, 600, 700); // Plasma wants it on the screen
            keyClick(Qt.Key_Escape);
            tryVerify(() => !auth.running);
            keyClick(Qt.Key_Space);
            enter("493817");
            verify(auth.unlocked);
        }
        function test_a_pin_typed_before_pam_asks_is_not_lost() {
            open(true);
            auth.startDelay = 600;
            enter("111222");
            tryCompare(auth, "left", 4);
            wait(200); // PAM is starting again
            enter("493817");
            compare(auth.unanswered, 1); // Plasma's own attempt, which PAM never sees
            verify(!auth.unlocked);
            tryVerify(() => auth.unlocked);
            compare(auth.answers, ["111222", "493817"]);
            auth.unanswered = 0;
        }
        function test_pressing_return_twice_uses_one_attempt() {
            open(true);
            type("111222");
            keyClick(Qt.Key_Return);
            keyClick(Qt.Key_Return);
            wait(400);
            compare(auth.answers, ["111222"]);
            compare(auth.left, 4);
            auth.unanswered = 0;
        }
        function test_an_early_pin_is_not_sent_as_the_password() {
            open(true);
            keyClick(Qt.Key_Escape);
            auth.left = 0;
            auth.startDelay = 600;
            keyClick(Qt.Key_Shift);
            enter("493817");
            wait(800);
            verify(auth.waiting);
            compare(auth.answers, []);
            auth.unanswered = 0;
        }
        function test_password_when_the_pin_cannot_be_checked() {
            open(true);
            auth.tpmWorks = false;
            enter("493817");
            verify(!hint.visible);
            compare(box.text, "");
            enter("parola");
            verify(auth.unlocked);
        }
        function test_wrong_pin_asks_for_the_pin_again() {
            open(true);
            enter("111222");
            verify(!auth.unlocked);
            verify(hint.visible);
            compare(box.text, "");
            shot("3-yanlis");
            enter("493817");
            verify(auth.unlocked);
        }
        function test_blocked_pin_falls_back_to_the_password() {
            open(true);
            for (let i = 0; i < 5; i++) {
                enter("111222");
            }
            compare(auth.left, 0);
            compare(lock.notification.split("\n").length, 1);
            verify(!hint.visible);
            verify(!toggle.visible);
            shot("4-engelli");
            enter("parola");
            verify(auth.unlocked);
        }
        function test_password_by_choice() {
            open(true);
            mouseClick(toggle);
            wait(100);
            verify(!hint.visible);
            compare(auth.promptForSecret, "Password: ");
            shot("5-sifre");
            enter("yanlis");
            verify(!auth.unlocked);
            tryCompare(auth, "waiting", true);
            compare(auth.promptForSecret, "Password: ", "the choice is kept after a wrong password");
            enter("parola");
            verify(auth.unlocked);
        }
        function test_back_to_the_pin() {
            open(true);
            mouseClick(toggle);
            wait(100);
            mouseClick(toggle);
            wait(100);
            verify(hint.visible);
            enter("493817");
            verify(auth.unlocked);
        }
        function test_password_typed_into_the_pin_box() {
            open(true);
            type("p");
            verify(!hint.visible);
            enter("arola");
            verify(auth.unlocked);
        }
        function test_too_short_pin_then_right_pin() {
            open(true);
            enter("4938");
            tryCompare(auth, "waiting", true);
            verify(hint.visible);
            enter("493817");
            verify(auth.unlocked);
        }
        function test_without_the_module_nothing_changes() {
            open(false);
            verify(!hint.visible);
            verify(!toggle.visible);
            enter("parola");
            verify(auth.unlocked);
        }
        function test_escape_and_return() {
            open(true);
            type("4938");
            keyClick(Qt.Key_Escape);
            wait(100);
            compare(box.text, "");
            keyClick(Qt.Key_Shift);
            tryVerify(() => auth.waiting);
            enter("493817");
            verify(auth.unlocked);
        }
    }
}
