// SPDX-License-Identifier: MIT OR Apache-2.0
// Colours and words that all windows share.
import QtQuick

QtObject {
    readonly property bool dark: choices.theme === "dark" || (choices.theme !== "light" && Qt.styleHints.colorScheme === Qt.Dark)
    readonly property color ink: dark ? "#f2f4f7" : "#16202c"
    readonly property color dim: dark ? "#aab4c0" : "#51606f"
    readonly property color field: dark ? "#20262e" : "#ffffff"
    readonly property color line: dark ? "#46515e" : "#b9c6d4"
    readonly property color blue: dark ? "#2f7de0" : "#0f5fc4"
    readonly property color link: dark ? "#7db4ff" : "#0f5fc4"
    readonly property color good: dark ? "#3fd6a5" : "#0b7a5b"
    readonly property color bad: dark ? "#ff8a93" : "#b3202f"
    readonly property color warn: dark ? "#ffb463" : "#8f4700"

    readonly property bool turkish: choices.language === "tr" || (choices.language !== "en" && Qt.locale().name.startsWith("tr"))
    function say(english: string, turkishText: string): string { return turkish ? turkishText : english }
}
