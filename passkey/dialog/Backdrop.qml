// SPDX-License-Identifier: MIT OR Apache-2.0
import QtQuick

Canvas {
    property bool dark
    onDarkChanged: requestPaint()
    onPaint: {
        const c = getContext("2d")
        c.reset()
        const sky = c.createLinearGradient(0, 0, width, height)
        sky.addColorStop(0, dark ? "#1a2029" : "#f7fafd")
        sky.addColorStop(1, dark ? "#1c2431" : "#e4ecf6")
        c.fillStyle = sky
        c.fillRect(0, 0, width, height)
        const glows = dark ? [[0.10, 1.05, 0.55, "#2b4fa8", 0.45], [0.42, 1.15, 0.45, "#4a3b9e", 0.35]]
                           : [[0.10, 1.05, 0.55, "#8fb6f2", 0.60], [0.42, 1.15, 0.45, "#b3a8f0", 0.45]]
        for (const [x, y, size, color, strength] of glows) {
            const glow = c.createRadialGradient(x * width, y * height, 0, x * width, y * height, size * width)
            glow.addColorStop(0, String(Qt.alpha(color, strength)))
            glow.addColorStop(1, String(Qt.alpha(color, 0)))
            c.fillStyle = glow
            c.fillRect(0, 0, width, height)
        }
    }
}
