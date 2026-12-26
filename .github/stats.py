#!/usr/bin/env python3
"""Draws the project's numbers as SVG, in English and Turkish, for the README.

usage: stats.py OUTPUT_DIRECTORY   (needs the full git history)
"""

import collections
import datetime
import pathlib
import re
import subprocess
import sys

DAYS = 30
LANGUAGES = {".rs": "Rust", ".qml": "QML", ".sh": "Shell", ".cpp": "C++", ".py": "Python"}
TEXT = {
    "en": {
        "title": "The project in numbers",
        "note": "Counted from the code and its history. Updated {}.",
        "tiles": ["Automated tests", "Lines of code, tests included", "Commits"],
        "days": f"Commits per day, last {DAYS} days",
        "lines": "Lines per language",
        "date": lambda d: f"{d.day} {d:%b}",
        "number": lambda n: f"{n:,}",
    },
    "tr": {
        "title": "Sayılarla proje",
        "note": "Koddan ve geçmişinden sayıldı. Güncelleme: {}.",
        "tiles": ["Otomatik test", "Kod satırı, testler dahil", "Commit"],
        "days": f"Günlük commit, son {DAYS} gün",
        "lines": "Dillere göre satır",
        "date": lambda d: f"{d.day} "
        + "Oca Şub Mar Nis May Haz Tem Ağu Eyl Eki Kas Ara".split()[d.month - 1],
        "number": lambda n: f"{n:,}".replace(",", "."),
    },
}


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def text(x, y, content, size=14, fill="#b9cde2", more=""):
    return f'<text x="{x:.1f}" y="{y:.1f}" fill="{fill}" font-size="{size}" {more}>{content}</text>'


def column(x, base, width, height, tip):
    """Round at the top, flat on the axis."""
    r = min(4, width / 2, height)
    return (
        f'<path fill="#7fb4e6" d="M{x:.1f} {base}V{base - height + r:.1f}q0 {-r:.1f} {r:.1f} {-r:.1f}'
        f'h{width - 2 * r:.1f}q{r:.1f} 0 {r:.1f} {r:.1f}V{base}Z"><title>{tip}</title></path>'
    )


def bar(x, y, width, height, tip):
    r = min(4, width)
    return (
        f'<path fill="#7fb4e6" d="M{x} {y}h{width - r:.1f}q{r:.1f} 0 {r:.1f} {r:.1f}v{height - 2 * r:.1f}'
        f'q0 {r:.1f} {-r:.1f} {r:.1f}H{x}Z"><title>{tip}</title></path>'
    )


def draw(words, today, tests, lines, per_day, commits):
    number, date = words["number"], words["date"]
    label = f'{words["title"]}: ' + ", ".join(
        f"{name} {number(n)}" for name, n in zip(words["tiles"], (tests, sum(lines.values()), commits))
    )
    out = [
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 420" '
        "font-family=\"system-ui, 'Segoe UI', 'Noto Sans', sans-serif\" "
        f'role="img" aria-label="{label}">',
        '<rect width="960" height="420" rx="14" fill="#12263c"/>',
        text(32, 44, words["title"], 21, "#fff", 'font-weight="600"'),
        text(32, 70, words["note"].format(f"{date(today)} {today.year}")),
    ]
    for i, (name, n) in enumerate(zip(words["tiles"], (tests, sum(lines.values()), commits))):
        x = 32 + i * 304
        out.append(f'<rect x="{x}" y="92" width="288" height="84" rx="10" fill="#1b3a5b"/>')
        out.append(text(x + 18, 132, number(n), 30, "#fff", 'font-weight="600"'))
        out.append(text(x + 18, 159, name))

    left, base, height, step = 56, 376, 112, 16
    out.append(text(32, 216, words["days"], 15, "#fff", 'font-weight="600"'))
    days = [today - datetime.timedelta(days=DAYS - 1 - i) for i in range(DAYS)]
    top = max([per_day[d] for d in days] + [2])
    top += top % 2
    for value in (top // 2, top):
        y = base - height * value / top
        out.append(f'<path d="M{left} {y:.1f}h{DAYS * step}" stroke="#29496b"/>')
        out.append(text(left - 8, y + 4, number(value), 12, more='text-anchor="end"'))
    for i, day in enumerate(days):
        if per_day[day]:
            tip = f"{date(day)}: {per_day[day]}"
            out.append(column(left + i * step + 2, base, step - 4, height * per_day[day] / top, tip))
    out.append(f'<path d="M{left} {base}h{DAYS * step}" stroke="#3f6f9f"/>')
    for i, anchor in ((0, "start"), (DAYS // 2, "middle"), (DAYS - 1, "end")):
        x = left + {"start": 0, "middle": i * step + step / 2, "end": DAYS * step}[anchor]
        out.append(text(x, base + 20, date(days[i]), 12, more=f'text-anchor="{anchor}"'))

    out.append(text(592, 216, words["lines"], 15, "#fff", 'font-weight="600"'))
    most = max(lines.values())
    for i, (language, n) in enumerate(lines.most_common()):
        y = 240 + i * 30
        out.append(text(592, y + 13, language, 13))
        width = max(3, 200 * n / most)
        out.append(bar(650, y, width, 16, f"{language}: {number(n)}"))
        out.append(text(650 + width + 8, y + 13, number(n), 13, "#fff"))
    return "\n".join(out + ["</svg>", ""])


def main():
    lines, tests = collections.Counter(), 0
    for name in git("ls-files", "-z").split("\0"):
        path = pathlib.Path(name)
        if language := LANGUAGES.get(path.suffix):
            code = path.read_text(encoding="utf-8")
            lines[language] += sum(1 for line in code.splitlines() if line.strip())
            if language == "Rust":
                tests += len(re.findall(r"^\s*#\[test\]", code, re.M))
    history = git("log", "--format=%cd", "--date=format-local:%Y-%m-%d").split()
    per_day = collections.Counter(map(datetime.date.fromisoformat, history))
    today = datetime.datetime.now(datetime.timezone.utc).date()
    target = pathlib.Path(sys.argv[1])
    target.mkdir(parents=True, exist_ok=True)
    for language, words in TEXT.items():
        picture = draw(words, today, tests, lines, per_day, len(history))
        (target / f"{language}.svg").write_text(picture, encoding="utf-8")


if __name__ == "__main__":
    main()
