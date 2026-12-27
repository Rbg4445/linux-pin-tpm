// SPDX-License-Identifier: MIT OR Apache-2.0
import QtQuick

Text {
    property Look look
    color: look.ink
    font.pixelSize: 14
    elide: Text.ElideRight
    // Websites choose some of the text.
    textFormat: Text.PlainText
}
