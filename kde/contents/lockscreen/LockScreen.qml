// SPDX-License-Identifier: MIT OR Apache-2.0

import QtQuick

// Plasma's own lock screen, loaded from where it is installed, so that its
// updates and fixes keep arriving. Everything else in this package comes from
// org.kde.plasma.desktop, the fallback of every shell package.
import "file:///usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen" as Plasma

Plasma.LockScreen {
    id: lockScreen

    // Loaded separately, so that a problem in the PIN box leaves Plasma's lock
    // screen working. Otherwise KDE would switch to its built-in emergency
    // screen, which loses the first answer (seen with Plasma 6.8.4).
    Loader {
        Component.onCompleted: setSource("PinMode.qml", { lockScreen: lockScreen })
    }
}
