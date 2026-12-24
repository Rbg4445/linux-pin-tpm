// SPDX-License-Identifier: MIT OR Apache-2.0

// Plasma's own lock screen, loaded from where it is installed, so that its
// updates and fixes keep arriving. Everything else in this package comes from
// org.kde.plasma.desktop, the fallback of every shell package.
import "file:///usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen" as Plasma

Plasma.LockScreen {
    id: lockScreen

    PinMode {
        lockScreen: lockScreen
    }
}
