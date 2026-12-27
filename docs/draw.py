#!/usr/bin/env python3
"""Draws the SVG pictures of the README files, in English and Turkish:  docs/draw.py

The .webp files next to them are the real windows and the real lock screen, drawn in
memory with a pretend user."""

import pathlib
from html import escape

HERE = pathlib.Path(__file__).parent
INK, DIM, LINE = "#16202c", "#46566a", "#c3d0de"
BLUE, VIOLET, GREEN, AMBER, RED = "#1565d8", "#5a35c9", "#0b7f6a", "#b4560f", "#b3202c"
DEFS = """<defs>
<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f8fafd"/><stop offset="1" stop-color="#e3ebf6"/></linearGradient>
<radialGradient id="g1" cx=".08" cy="1.1" r=".75"><stop offset="0" stop-color="#8fb6f2" stop-opacity=".6"/><stop offset="1" stop-color="#8fb6f2" stop-opacity="0"/></radialGradient>
<radialGradient id="g2" cx=".45" cy="1.25" r=".6"><stop offset="0" stop-color="#b3a8f0" stop-opacity=".5"/><stop offset="1" stop-color="#b3a8f0" stop-opacity="0"/></radialGradient>
<linearGradient id="bv" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1c7be0"/><stop offset="1" stop-color="#5a35c9"/></linearGradient>
<linearGradient id="gr" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2bd3b0"/><stop offset="1" stop-color="#0fa58a"/></linearGradient>
<linearGradient id="am" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f0a13c"/><stop offset="1" stop-color="#d9662a"/></linearGradient>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="5" stdDeviation="8" flood-color="#284678" flood-opacity=".16"/></filter>
<marker id="ar" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#1565d8"/></marker>
<marker id="aa" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#b4560f"/></marker>
</defs>"""


def text(x, y, words, size=18, color=INK, bold=False, middle=False, mono=False):
    extra = (' font-weight="700"' if bold else "") + (' text-anchor="middle"' if middle else "")
    if mono:
        extra += " font-family=\"ui-monospace,'Noto Sans Mono',monospace\""
    return f'<text x="{x}" y="{y}" font-size="{size}" fill="{color}"{extra}>{escape(words)}</text>'


def lines(x, y, words, size=16, color=DIM, middle=False, step=1.4):
    return "".join(text(x, y + i * size * step, w, size, color, middle=middle) for i, w in enumerate(words.split("|")))


def panel(x, y, w, h, r=14, fill="#fff", stroke="none"):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{stroke}" filter="url(#sh)"/>'


PENGUIN = """<path d="M50 4c12 9 28 14 45 14v36c0 27-20 44-45 54C25 98 5 81 5 54V18c17 0 33-5 45-14z" fill="url(#bv)"/>
<g fill="#101b33"><ellipse cx="31" cy="64" rx="5" ry="14" transform="rotate(20 31 64)"/><ellipse cx="69" cy="64" rx="5" ry="14" transform="rotate(-20 69 64)"/><ellipse cx="50" cy="60" rx="20" ry="29"/></g>
<g fill="#fff"><ellipse cx="50" cy="69" rx="14.500" ry="19"/><ellipse cx="43" cy="48" rx="7.500" ry="8.700"/><ellipse cx="57" cy="48" rx="7.500" ry="8.700"/></g>
<g fill="#101b33"><circle cx="45" cy="48" r="2.700"/><circle cx="55" cy="48" r="2.700"/></g>
<g fill="#ffa62b"><path d="M44 54h12l-6 7z"/><ellipse cx="41" cy="89" rx="7.500" ry="3.500"/><ellipse cx="59" cy="89" rx="7.500" ry="3.500"/></g>"""
W = 'fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"'
PINS = "".join(f"M{p} 22v-8M{p} 78v8M22 {p}h-8M78 {p}h8" for p in (36, 50, 64))
# White on a coloured tile, 100 by 100.
ICONS = {
    "chip": ("bv", f'<path d="{PINS}" {W}/><rect x="25" y="25" width="50" height="50" rx="8" {W}/><circle cx="50" cy="50" r="8" fill="#fff"/>'),
    "lock": ("gr", f'<path d="M35 47V37a15 15 0 0 1 30 0v10" {W}/><rect x="27" y="47" width="46" height="33" rx="7" fill="#fff"/>'),
    "key": ("bv", f'<circle cx="35" cy="50" r="14" {W}/><path d="M49 50h32v13M67 50v10" {W}/>'),
    "browser": ("bv", f'<rect x="18" y="24" width="64" height="52" rx="7" {W}/><path d="M18 40h64" {W}/><circle cx="50" cy="58" r="6" fill="#fff"/>'),
    "terminal": ("bv", f'<rect x="16" y="22" width="68" height="56" rx="7" {W}/><path d="M30 40l11 10-11 10M50 62h18" {W}/>'),
    "clock": ("am", f'<circle cx="50" cy="50" r="30" {W}/><path d="M50 32v19l13 8" {W}/>'),
    "screen": ("bv", f'<rect x="17" y="22" width="66" height="44" rx="6" {W}/><path d="M50 66v13M35 80h30" {W}/><circle cx="50" cy="44" r="6" fill="#fff"/>'),
    "person": ("gr", f'<circle cx="50" cy="36" r="13" {W}/><path d="M25 79c2-18 13-25 25-25s23 7 25 25" {W}/>'),
    "people": ("gr", f'<circle cx="38" cy="38" r="11" {W}/><path d="M17 76c2-15 11-21 21-21s19 6 21 21M62 29a11 11 0 0 1 2 21M69 57c8 2 13 8 14 19" {W}/>'),
    "code": ("bv", f'<path d="M36 32L18 50l18 18M64 32l18 18-18 18M56 26L44 74" {W}/>'),
    "disk": ("am", f'<ellipse cx="50" cy="30" rx="27" ry="10" {W}/><path d="M23 30v40c0 6 12 10 27 10s27-4 27-10V30M23 50c0 6 12 10 27 10s27-4 27-10" {W}/>'),
    "check": ("gr", f'<path d="M25 52l17 17 34-37" {W}/>'),
    "warning": ("am", f'<path d="M50 20l34 58H16z" {W}/><path d="M50 42v14" {W}/><circle cx="50" cy="67" r="3.500" fill="#fff"/>'),
    "box": ("bv", f'<path d="M50 18l31 15v35L50 83 19 68V33zM19 33l31 15 31-15M50 48v35" {W}/>'),
    "chart": ("bv", f'<path d="M20 22v58h62" {W}/><path d="M36 68V54M52 68V42M68 68V30" {W}/>'),
    "words": ("gr", '<text x="50" y="66" font-size="44" font-weight="700" fill="#fff" text-anchor="middle">Aş</text>'),
}


def icon(name, x, y, size):
    if name == "penguin":
        return f'<g transform="translate({x} {y}) scale({size / 112})">{PENGUIN}</g>'
    color, shape = ICONS[name]
    return (f'<g transform="translate({x} {y}) scale({size / 100})"><rect width="100" height="100" rx="22" '
            f'fill="url(#{color})"/>{shape}</g>')


def picture(w, h, alt, body, style=""):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{escape(alt)}" '
            f"font-family=\"system-ui,'Segoe UI','Noto Sans',sans-serif\">{style}{DEFS}"
            f'<clipPath id="c"><rect width="{w}" height="{h}" rx="18"/></clipPath><g clip-path="url(#c)">'
            f'<rect width="{w}" height="{h}" fill="url(#bg)"/><rect width="{w}" height="{h}" fill="url(#g1)"/>'
            f'<rect width="{w}" height="{h}" fill="url(#g2)"/>{body}</g>'
            f'<rect x=".5" y=".5" width="{w - 1}" height="{h - 1}" rx="18" fill="none" stroke="{LINE}"/></svg>\n')


# ---- The top of the page: four digits appear and the lock opens. It rests in the last state.
def hero(t):
    style = """<style>
@media (prefers-reduced-motion:no-preference){
.d{animation:d 6s infinite both}.d2{animation-name:d2}.d3{animation-name:d3}.d4{animation-name:d4}
.open{animation:o 6s infinite both}.shut{animation:s 6s infinite both}
@keyframes d{0%,8%{opacity:.12}12%,94%{opacity:1}100%{opacity:.12}}
@keyframes d2{0%,16%{opacity:.12}20%,94%{opacity:1}100%{opacity:.12}}
@keyframes d3{0%,24%{opacity:.12}28%,94%{opacity:1}100%{opacity:.12}}
@keyframes d4{0%,32%{opacity:.12}36%,94%{opacity:1}100%{opacity:.12}}
@keyframes o{0%,46%{opacity:0}50%,94%{opacity:1}100%{opacity:0}}
@keyframes s{0%,46%{opacity:1}50%,94%{opacity:0}100%{opacity:1}}}
.shut{opacity:0}</style>"""
    b = panel(150, 58, 230, 288, 20)
    b += "".join(f'<rect x="{174 + c * 63}" y="{82 + r * 56}" width="54" height="46" rx="9" fill="#e2e9f1"/>'
                 for r in range(3) for c in range(3))
    b += panel(182, 264, 240, 64, 13)
    b += "".join(f'<circle class="d d{i + 1}" cx="{210 + i * 38}" cy="296" r="9.500" fill="{c}"/>'
                 for i, c in enumerate(("#1565d8", "#3158d6", "#4c4bd5", "#6a3fd4")))
    b += f'<g class="open">{icon("check", 358, 264, 64)}</g>'
    b += (f'<g class="shut"><rect x="358" y="264" width="64" height="64" rx="14" fill="#6b7b8f"/>'
          f'<g transform="translate(358 264) scale(.64)">{ICONS["lock"][1]}</g></g>')
    b += icon("penguin", 74, 34, 172)
    b += text(500, 146, "PinGuin", 88, bold=True) + lines(504, 204, t[0], 30, INK, step=1.35)
    x = 504
    for word in t[1]:
        w = 30 + len(word) * 11.5
        b += f'<rect x="{x}" y="272" width="{w}" height="40" rx="20" fill="#fff" stroke="{LINE}"/>' + text(x + w / 2, 299, word, 19, middle=True)
        x += w + 12
    return picture(1200, 400, "PinGuin: " + t[0].replace("|", " "), b + text(504, 352, t[2], 19, DIM), style)


def banner(name, t):
    b = "".join(f'<circle cx="{1010 + i * 30}" cy="{18 + j * 30}" r="3" fill="{BLUE}" opacity=".13"/>' for i in range(7) for j in range(5))
    b += icon(name, 40, 28, 96 if name != "penguin" else 100) + text(172, 70, t[0], 34, bold=True) + text(172, 110, t[1], 21, DIM)
    return picture(1200, 152, f"{t[0]}. {t[1]}", b)


def card(name, t):
    return picture(590, 190, f"{t[0]}. {t[1].replace('|', ' ')}",
                   icon(name, 26, 26, 72) + text(118, 56, t[0], 25, bold=True) + lines(118, 90, t[1], 18.5))


def flow(t, icons, fallback=None):
    """Four steps, and for the first picture the way out below them."""
    h, b = 396 if fallback else 300, ""
    for i, (name, step) in enumerate(zip(icons, t[:4])):
        x = 30 + i * 294
        b += panel(x, 30, 258, 190) + icon(name, x + 97, 50, 64) + text(x + 129, 146, step[0], 21, bold=True, middle=True)
        b += lines(x + 129, 173, step[1], 16.5, middle=True)
        if i < 3:
            b += f'<path d="M{x + 262} 125h27" stroke="{BLUE}" stroke-width="3" marker-end="url(#ar)"/>'
    if fallback:
        b += f'<path d="M453 222v64" stroke="{AMBER}" stroke-width="3" stroke-dasharray="7 6" marker-end="url(#aa)"/>'
        b += text(474, 260, fallback[0], 17, AMBER) + panel(324, 290, 258, 78, 14, "#fff7ea", "#e3b06a")
        b += text(453, 324, fallback[1], 20, bold=True, middle=True) + text(453, 349, fallback[2], 16.5, DIM, middle=True)
        b += lines(620, 318, t[4], 17.5)
    else:
        b += lines(34, 256, t[4], 17.5)
    alt = " → ".join(f"{s[0]}: {s[1].replace('|', ' ')}" for s in t[:4])
    return picture(1200, h, alt, b)


def block_times(t):
    minutes = [min(5 * 2 ** i, 1440) for i in range(10)]
    b = text(40, 54, t[0], 25, bold=True) + text(40, 84, t[1], 18, DIM)
    b += f'<path d="M40 380h1120" stroke="{LINE}" stroke-width="1.500"/>'
    for i, m in enumerate(minutes):
        h, x = max(m / 1440 * 230, 3), 58 + i * 112
        label = f"{m} {t[2]}" if m < 60 else f"{m // 60} {t[3]}" + (f" {m % 60}" if m % 60 else "")
        r = min(4, h)
        b += f'<path d="M{x} 380v{-(h - r)}q0 {-r} {r} {-r}h{76 - 2 * r}q{r} 0 {r} {r}v{h - r}z" fill="{BLUE}"/>'
        b += text(x + 38, 380 - h - 10, label, 17, INK, True, True) + text(x + 38, 406, f"{i + 1}.", 16, DIM, middle=True)
    return picture(1200, 430, f"{t[0]} {t[1]}", b)


def wrong_pin(t):
    b = f'<path d="M80 74h1040" stroke="{LINE}" stroke-width="4"/>'
    for i, (name, step) in enumerate(zip(("warning", "clock", "lock", "key"), t)):
        x = 30 + i * 290
        b += icon(name, x + 20, 42, 64) + text(x + 20, 142, step[0], 21, bold=True) + lines(x + 20, 171, step[1], 17)
    return picture(1200, 250, "; ".join(f"{s[0]}: {s[1].replace('|', ' ')}" for s in t), b)


def table(t):
    """Which command turns on what."""
    b, x = "", (40, 520, 860)
    b += "".join(text(x[i], 56, w, 19, INK, True, mono=i > 0) for i, w in enumerate(t[0]))
    for r, row in enumerate(t[1:]):
        y = 78 + r * 54
        b += f'<path d="M40 {y}h1120" stroke="{LINE}"/>' + icon(row[0], 40, y + 9, 36) + text(92, y + 34, row[1], 19)
        for i, words in enumerate(row[2:]):
            on = words.startswith("+")
            b += f'<circle cx="{x[i + 1] + 8}" cy="{y + 27}" r="7" fill="{GREEN if on else "none"}" stroke="{GREEN if on else "#7c8b9c"}" stroke-width="2"/>'
            b += text(x[i + 1] + 28, y + 34, words.lstrip("+"), 19, GREEN if on else DIM, on)
    return picture(1200, 78 + 54 * (len(t) - 1) + 14, "; ".join(f"{r[1]}: {r[2].lstrip('+')} / {r[3].lstrip('+')}" for r in t[1:]), b)


def protects(t):
    b = ""
    for i, (title, points) in enumerate(t):
        x, color, sign = 30 + i * 580, (GREEN, AMBER)[i], ("check", "warning")[i]
        b += panel(x, 28, 560, 268) + icon(sign, x + 24, 48, 44) + text(x + 84, 79, title, 23, color, True)
        for j, point in enumerate(points):
            b += f'<circle cx="{x + 32}" cy="{126 + j * 42}" r="4.500" fill="{color}"/>' + text(x + 50, 132 + j * 42, point, 18)
    return picture(1200, 326, ". ".join(f"{a}: {'; '.join(p)}" for a, p in t), b)


def quarter(t):
    b = text(40, 54, t[0], 25, bold=True) + text(40, 84, t[1], 18, DIM)
    for i in range(32):
        kept = i >= 24
        b += (f'<rect x="{40 + i * 35}" y="112" width="29" height="46" rx="6" fill="{"#fff" if kept else BLUE}" '
              f'stroke="{AMBER if kept else BLUE}" stroke-width="2"{" stroke-dasharray=\"5 4\"" if kept else ""}/>')
    b += text(848, 192, t[2], 18, BLUE, True).replace("<text", '<text text-anchor="end"') + text(880, 192, t[3], 18, AMBER, True)
    return picture(1200, 222, f"{t[0]}. {t[1]}", b)


def tried(t, systems):
    """What tests/vm.sh found: checks passed in each part, for each system."""
    b = text(40, 54, t["title"], 25, bold=True) + text(40, 84, t["below"], 18, DIM)
    for i, (number, words) in enumerate(t["tiles"]):
        x = 40 + i * 380
        b += panel(x, 108, 360, 112) + text(x + 24, 160, number, 38, bold=True) + text(x + 24, 194, words, 17.5, DIM)
    x = (40, 330, 500, 670, 840, 1010)
    b += "".join(text(x[i], 266, words, 17.5, DIM, True) for i, words in enumerate(t["columns"]))
    for r, (name, *parts) in enumerate(systems):
        y = 284 + r * 46
        b += f'<path d="M40 {y}h1120" stroke="{LINE}"/>' + text(40, y + 30, name, 19, bold=True)
        for i, (good, of) in enumerate([*parts, tuple(map(sum, zip(*parts)))]):
            color, mark = (GREEN, "M-5 0l4 4 7-8") if good == of else (RED, "M-4 -4l8 8M4 -4l-8 8")
            b += f'<g transform="translate({x[i + 1] + 10} {y + 23})"><circle r="10" fill="{color}"/><path d="{mark}" fill="none" stroke="#fff" stroke-width="2.500"/></g>'
            b += text(x[i + 1] + 30, y + 30, f"{good} / {of}", 19, bold=i == 4)
    alt = f"{t['title']}. " + "; ".join(f"{words}: {number}" for number, words in t["tiles"])
    return picture(1200, 284 + 46 * len(systems) + 12, alt, b)


# Run 3 of 27 December 2026: before and installing, signing in, after a restart, removing.
SYSTEMS = [(name, (5, 5), (8, 8), (5, 5), (4, 4)) for name in (
    "Fedora 45", "Ubuntu 26.04", "Debian 13", "openSUSE Tumbleweed", "openSUSE Leap 16.0")]
CHECKS = "{} / {}".format(*(sum(part[i] for _, *parts in SYSTEMS for part in parts) for i in (0, 1)))


EN = {
    "hero": hero((
        "Sign in to Linux with a PIN|that your TPM chip checks", ["Lock screen", "sudo", "Passkeys", "SSH", "Git"],
        "Open source and experimental. Your password keeps working.")),
    "section-how": banner("chip", ("The chip decides", "A right PIN is a signature from the TPM, not a match with a file.")),
    "section-install": banner("box", ("One command to install, one to remove", "Your password works before, during and after.")),
    "section-lock": banner("screen", ("Back to work with a few digits", "The PIN box sits in Plasma's own lock screen.")),
    "section-passkeys": banner("browser", ("Websites without passwords", "The key lives in the chip, and only your PIN wakes it.")),
    "section-ssh": banner("terminal", ("The same key for servers and commits", "OpenSSH and Git use it like a hardware security key.")),
    "section-security": banner("penguin", ("What it stops, and what it does not", "We would rather tell you than have you find out.")),
    "section-tests": banner("check", ("Tested without touching your system", "Every test brings a simulated TPM of its own.")),
    "section-numbers": banner("chart", ("The project in numbers", "Counted anew every day, by a program.")),
    "section-join": banner("people", ("Wanted: other computers", "Two have been tried so far. Yours could be the third.")),
    "how-it-works": flow([
        ("Lock screen, sudo", "you type|the PIN"), ("PAM module", "checks who is asking|and from where"),
        ("PIN daemon", "counts the attempts|and asks the chip"), ("TPM chip", "signs only with|the right PIN"),
        "The PIN is never stored, and the chip never sees it as typed.|If anything breaks, you are asked for the password."],
        ("screen", "penguin", "clock", "chip"), ("wrong, blocked or broken", "Your password", "always works")),
    "passkey-flow": flow([
        ("Website", "asks for|a passkey"), ("Browser", "sees an ordinary|security key"),
        ("PIN window", "shows the website's name,|asks for the PIN"), ("TPM chip", "signs only with|the right PIN"),
        "Each website gets a key of its own, and only this chip can use it. The website never sees the PIN."],
        ("browser", "key", "lock", "chip")),
    "ssh-flow": flow([
        ("ssh, git commit -S", "wants a|signature"), ("OpenSSH", "finds the key|as ecdsa-sk"),
        ("PIN window", "opens for every login|and every signature"), ("TPM chip", "signs only with|the right PIN"),
        "The file in ~/.ssh is of no use on another computer. Keep a second way into every server."],
        ("terminal", "key", "lock", "chip")),
    "block-times": block_times(("How long does a block last?", "Each one lasts twice as long as the one before, up to 24 hours. The right PIN starts over.", "min", "h")),
    "wrong-pin": wrong_pin([
        ("A wrong PIN", "It is counted before|the chip is even asked."), ("One minute later", "No right PIN since? A message|appears on your desktop."),
        ("Five in a row", "The PIN is blocked everywhere|at once: screen, sudo, sites."), ("Meanwhile", "Your password works,|as it always does.")]),
    "install-modes": table([
        ("", "install", "install passkey"), ("screen", "KDE lock screen", "+on", "unchanged"),
        ("terminal", "sudo", "if you turn it on", "unchanged"), ("lock", "Administrator windows", "if you turn it on", "unchanged"),
        ("browser", "Passkeys, SSH, Git", "if you turn it on", "+on"), ("key", "Your password", "keeps working", "keeps working")]),
    "protects": protects([
        ("Stops", ["Guessing: blocked after 5 wrong PINs", "Reading the PIN from a disk without its computer", "Another account trying your PIN", "Using your passkeys on another computer"]),
        ("Does not stop", ["Malware in your own account", "A stolen computer whose disk is not encrypted", "Whoever is root already", "Someone who watches you type"])]),
    "tried-systems": tried({
        "title": "Five real systems, started and restarted",
        "below": "Virtual machines with a simulated TPM, 27 December 2026. Not a real chip and not a desktop.",
        "tiles": [(CHECKS, "checks passed in 5 virtual machines"), ("7 / 7", "distributions passed in containers"), ("2", "real computers tried so far")],
        "columns": ("", "Installing", "Signing in", "After a restart", "Removing", "Together")}, SYSTEMS),
    "attempts-kept": quarter(("The last attempts are never used", "The chip counts wrong PINs for disk encryption too. Example: a chip that allows 32.", "PinGuin stops here at the latest", "kept for the others")),
    "card-chip": card("chip", ("Bound to this chip", "The PIN is worthless on any|other computer. Copying the|disk does not take it along.")),
    "card-password": card("key", ("The password stays", "Leave the PIN empty, or type|the password right there.|You never depend on the PIN.")),
    "card-block": card("clock", ("Five tries", "Then the PIN is blocked for|5 minutes, longer each time.|A restart does not help.")),
    "card-here": card("person", ("Only for you, only here", "No other account can try your|PIN, and SSH logins to your|computer never ask for it.")),
    "card-stored": card("disk", ("Never written down", "The PIN is stretched with|Argon2id and used only once.|No file contains it.")),
    "card-switch": card("screen", ("A switch for each place", "Turn it on for the lock screen,|sudo, administrator windows or|websites, and off again.")),
    "card-language": card("words", ("English and Turkish", "Windows, messages and setup|follow the language|of your system.")),
    "card-open": card("code", ("Open to inspect", "Written in Rust. The tests log in|for real, against a simulated chip,|after every change.")),
}
TR = {
    "hero": hero((
        "Linux'a, TPM çipinin denetlediği|bir PIN ile giriş yap", ["Kilit ekranı", "sudo", "Passkey", "SSH", "Git"],
        "Açık kaynak ve deneysel. Şifren çalışmaya devam eder.")),
    "section-how": banner("chip", ("Kararı çip verir", "Doğru PIN, bir dosyayla eşleşme değil, TPM'in attığı imzadır.")),
    "section-install": banner("box", ("Tek komutla kurulur, tek komutla kalkar", "Şifren önce de, kurulurken de, sonra da çalışır.")),
    "section-lock": banner("screen", ("Birkaç rakamla işine dön", "PIN kutusu, Plasma'nın kendi kilit ekranının içindedir.")),
    "section-passkeys": banner("browser", ("Şifresiz siteler", "Anahtar çipin içinde durur, onu yalnızca PIN'in uyandırır.")),
    "section-ssh": banner("terminal", ("Sunucular ve commit'ler için aynı anahtar", "OpenSSH ve Git, onu donanım anahtarı gibi kullanır.")),
    "section-security": banner("penguin", ("Neyi durdurur, neyi durdurmaz", "Kendin fark etmeden önce biz söyleyelim.")),
    "section-tests": banner("check", ("Sistemine dokunmadan denenir", "Her test kendi sanal TPM'ini getirir.")),
    "section-numbers": banner("chart", ("Sayılarla proje", "Bir program her gün yeniden sayar.")),
    "section-join": banner("people", ("Başka bilgisayarlar aranıyor", "Şimdiye kadar ikisinde denendi. Üçüncüsü seninki olabilir.")),
    "how-it-works": flow([
        ("Kilit ekranı, sudo", "PIN'i|yazarsın"), ("PAM modülü", "kimin, nereden|sorduğuna bakar"),
        ("PIN servisi", "denemeleri sayar|ve çipe sorar"), ("TPM çipi", "yalnızca doğru|PIN ile imzalar"),
        "PIN hiçbir yere kaydedilmez, çip de onu yazıldığı gibi görmez.|Bir sorun çıkarsa şifre sorulur."],
        ("screen", "penguin", "clock", "chip"), ("yanlış, engelli veya bozuk", "Şifren", "her zaman çalışır")),
    "passkey-flow": flow([
        ("Site", "passkey|ister"), ("Tarayıcı", "sıradan bir güvenlik|anahtarı görür"),
        ("PIN penceresi", "sitenin adını gösterir,|PIN'i sorar"), ("TPM çipi", "yalnızca doğru|PIN ile imzalar"),
        "Her sitenin anahtarı ayrıdır ve yalnızca bu çipte çalışır. Site PIN'i hiç görmez."],
        ("browser", "key", "lock", "chip")),
    "ssh-flow": flow([
        ("ssh, git commit -S", "imza|ister"), ("OpenSSH", "anahtarı ecdsa-sk|olarak bulur"),
        ("PIN penceresi", "her girişte ve|her imzada açılır"), ("TPM çipi", "yalnızca doğru|PIN ile imzalar"),
        "~/.ssh içindeki dosya başka bilgisayarda işe yaramaz. Her sunucuya ikinci bir giriş yolu bırak."],
        ("terminal", "key", "lock", "chip")),
    "block-times": block_times(("Engel ne kadar sürer?", "Her engel öncekinin iki katı sürer, en çok 24 saat. Doğru PIN girilince baştan başlar.", "dk", "sa")),
    "wrong-pin": wrong_pin([
        ("Yanlış bir PIN", "Daha çipe sorulmadan|sayılır."), ("Bir dakika sonra", "Doğrusu girilmediyse|masaüstünde bildirim çıkar."),
        ("Art arda beş yanlış", "PIN her yerde birden|engellenir: ekran, sudo, site."), ("Bu sırada", "Şifren her zamanki gibi|çalışır.")]),
    "install-modes": table([
        ("", "install", "install passkey"), ("screen", "KDE kilit ekranı", "+açık", "değişmez"),
        ("terminal", "sudo", "istersen açarsın", "değişmez"), ("lock", "Yönetici izni pencereleri", "istersen açarsın", "değişmez"),
        ("browser", "Passkey, SSH, Git", "istersen açarsın", "+açık"), ("key", "Şifren", "çalışmaya devam eder", "çalışmaya devam eder")]),
    "protects": protects([
        ("Durdurur", ["Tahmin etmeyi: 5 yanlış PIN'de engeller", "Bilgisayarı olmadan diskten PIN okumayı", "Başka bir hesabın PIN'ini denemesini", "Passkey'lerini başka bilgisayarda kullanmayı"]),
        ("Durdurmaz", ["Kendi hesabına bulaşan zararlı programı", "Diski şifresiz bir bilgisayarın çalınmasını", "Zaten root olmuş birini", "PIN'i yazarken seni izleyeni"])]),
    "tried-systems": tried({
        "title": "Beş gerçek sistem, açıldı ve yeniden başlatıldı",
        "below": "Sanal TPM'li sanal makineler, 27 Aralık 2026. Gerçek çip ve masaüstü değil.",
        "tiles": [(CHECKS, "madde 5 sanal makinede geçti"), ("7 / 7", "dağıtım kapsayıcıda geçti"), ("2", "gerçek bilgisayarda denendi")],
        "columns": ("", "Kurulum", "Giriş", "Yeniden başlatınca", "Kaldırma", "Toplam")}, SYSTEMS),
    "attempts-kept": quarter(("Son haklar hiç kullanılmaz", "Çip, disk şifrelemesinin yanlış PIN'lerini de sayar. Örnek: 32 hak veren bir çip.", "PinGuin en geç burada durur", "diğerlerine kalır")),
    "card-chip": card("chip", ("Bu çipe bağlı", "PIN başka bilgisayarda hiçbir|işe yaramaz. Diski kopyalayan|onu da almış olmaz.")),
    "card-password": card("key", ("Şifre yerinde kalır", "PIN'i boş geç veya şifreni|doğrudan oraya yaz.|PIN'e mahkûm değilsin.")),
    "card-block": card("clock", ("Beş deneme", "Sonra PIN 5 dakika engellenir,|her seferinde daha uzun.|Yeniden başlatmak kaldırmaz.")),
    "card-here": card("person", ("Yalnızca sana, yalnızca burada", "PIN'ini başka hesap deneyemez.|Bilgisayarına SSH ile girişte|PIN hiç sorulmaz.")),
    "card-stored": card("disk", ("Hiçbir yere yazılmaz", "PIN Argon2id ile güçlendirilir,|yalnızca bir kez kullanılır.|Hiçbir dosyada bulunmaz.")),
    "card-switch": card("screen", ("Her yer için bir düğme", "Kilit ekranı, sudo, yönetici|pencereleri ve siteler için ayrı|ayrı aç, istersen kapat.")),
    "card-language": card("words", ("Türkçe ve İngilizce", "Pencereler, mesajlar ve kurulum|sisteminin diline göre|değişir.")),
    "card-open": card("code", ("İncelemeye açık", "Rust ile yazıldı. Testler her|değişiklikten sonra sanal bir|çiple gerçekten giriş yapar.")),
}
for folder, pictures in (("en", EN), ("tr", TR)):
    (HERE / folder).mkdir(exist_ok=True)
    for name, svg in pictures.items():
        (HERE / folder / f"{name}.svg").write_text(svg)
print(len(EN), len(TR))
