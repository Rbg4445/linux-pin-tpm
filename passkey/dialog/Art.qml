// SPDX-License-Identifier: MIT OR Apache-2.0
// A shield with a penguin, a number pad, and four dots with a lock.
import QtQuick

Canvas {
    id: art
    property bool dark
    property string mood: "open" // open, closed, problem
    width: 250; height: 230
    onDarkChanged: requestPaint()
    onMoodChanged: requestPaint()

    function box(c: var, x: real, y: real, w: real, h: real, r: real) {
        c.beginPath()
        c.roundedRect(x, y, w, h, r, r)
        c.fill()
    }
    function raised(c: var, x: real, y: real, w: real, h: real, r: real, color: string) {
        for (let i = 6; i > 0; i--) {
            c.fillStyle = dark ? "rgba(0,0,0,0.06)" : "rgba(40,70,120,0.022)"
            box(c, x - i, y - i + 4, w + 2 * i, h + 2 * i, r + i)
        }
        c.fillStyle = color
        box(c, x, y, w, h, r)
    }
    onPaint: {
        const c = getContext("2d")
        c.reset()
        raised(c, 62, 26, 150, 186, 12, dark ? "#2c343f" : "#ffffff")
        for (let i = 0; i < 9; i++) {
            const x = 78 + (i % 3) * 41, y = 42 + Math.floor(i / 3) * 37
            const key = c.createLinearGradient(x, y, x + 36, y + 32)
            key.addColorStop(0, dark ? "#3b4552" : "#e9eef4")
            key.addColorStop(1, dark ? "#343d49" : "#dbe3ec")
            c.fillStyle = key
            box(c, x, y, 36, 32, 5)
        }

        raised(c, 82, 158, 156, 42, 8, dark ? "#39434f" : "#ffffff")
        const dots = c.createLinearGradient(96, 0, 190, 0)
        dots.addColorStop(0, dark ? "#5aa0ff" : "#1565d8")
        dots.addColorStop(1, dark ? "#a58bff" : "#6a3fd4")
        c.fillStyle = dots
        for (let i = 0; i < 4; i++) {
            c.beginPath()
            c.arc(103 + i * 25, 179, 6, 0, 2 * Math.PI)
            c.fill()
        }

        const tile = c.createLinearGradient(196, 158, 238, 200)
        tile.addColorStop(0, mood === "problem" ? "#f0a13c" : mood === "closed" ? "#7d8da0" : "#2bd3b0")
        tile.addColorStop(1, mood === "problem" ? "#d9662a" : mood === "closed" ? "#5f6f82" : "#0fa58a")
        c.fillStyle = tile
        box(c, 196, 158, 42, 42, 8)
        c.fillStyle = "#ffffff"
        box(c, 207, 177, 20, 14, 3)
        c.strokeStyle = "#ffffff"
        c.lineWidth = 3
        c.beginPath()
        const lift = mood === "open" ? 3 : 0
        c.moveTo(211, 178 - lift * 0.3)
        c.lineTo(211, 174 - lift)
        c.arc(217, 174 - lift, 6, Math.PI, 0)
        if (!lift) c.lineTo(223, 178)
        c.stroke()

        // The shield.
        const shield = c.createLinearGradient(14, 14, 96, 116)
        shield.addColorStop(0, "#1c7be0")
        shield.addColorStop(1, "#5a35c9")
        c.fillStyle = shield
        c.beginPath()
        c.moveTo(56, 10)
        c.bezierCurveTo(68, 20, 84, 25, 100, 25)
        c.lineTo(100, 62)
        c.bezierCurveTo(100, 90, 80, 108, 56, 118)
        c.bezierCurveTo(32, 108, 12, 90, 12, 62)
        c.lineTo(12, 25)
        c.bezierCurveTo(28, 25, 44, 20, 56, 10)
        c.fill()

        // Its penguin.
        const oval = (x, y, w, h, color) => {
            c.fillStyle = color
            c.beginPath()
            c.ellipse(x - w / 2, y - h / 2, w, h)
            c.fill()
        }
        const coat = "#101b33"
        for (const side of [-1, 1]) {
            c.save()
            c.translate(56 + side * 19, 70)
            c.rotate(-side * 0.35)
            oval(0, 0, 10, 28, coat)
            c.restore()
        }
        oval(56, 67, 42, 58, coat)
        oval(56, 75, 30, 38, "#ffffff")
        oval(49, 54, 16, 18, "#ffffff")
        oval(63, 54, 16, 18, "#ffffff")
        oval(51, 54, 5, 6, coat)
        oval(61, 54, 5, 6, coat)
        c.fillStyle = "#ffa62b"
        c.beginPath()
        c.moveTo(50, 60)
        c.lineTo(62, 60)
        c.lineTo(56, 68)
        c.fill()
        oval(47, 96, 15, 7, "#ffa62b")
        oval(65, 96, 15, 7, "#ffa62b")
    }
}
