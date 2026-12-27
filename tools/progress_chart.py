"""Draw the progress pictures of the README, the site and docs/PROGRESS.md as SVG, without dependencies.

Three pictures, each for a light and a dark page (GitHub picks one through <picture>):
  progress-light.svg, progress-dark.svg    one row per measure: the current figure in large type, a bar
                                           against 100%, and its history on its own scale; the releases
                                           are marked across all rows
  features-light.svg, features-dark.svg    the original's features by group: working, partial, missing
  code-light.svg, code-dark.svg            lines of DRIG's own Rust code since the first day, stacked
Called by tools/progress_report.py with the numbers of docs/progress/progress.json; docs/PROGRESS.md
sections 4 and 8 define them. Colours: three hues that stay apart for colour-blind readers on both
backgrounds; text never carries the colour of a series.
"""
from __future__ import annotations

import datetime as dt
from html import escape

THEMES = {
    "light": {"ink": "#1f2328", "soft": "#59636e", "grid": "#d1d9e0", "track": "#e6eaef",
              "blue": "#257de0", "orange": "#e0601f", "aqua": "#00917a", "half": "#9dc8f7", "surface": "#ffffff"},
    "dark": {"ink": "#f0f6fc", "soft": "#9198a1", "grid": "#3d444d", "track": "#262c36",
             "blue": "#338ced", "orange": "#e76624", "aqua": "#00a888", "half": "#1f558f", "surface": "#0d1117"},
}
FONT = "system-ui,-apple-system,Segoe UI,Helvetica,Arial,sans-serif"
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()


def day(iso: str) -> int:
    return dt.date.fromisoformat(iso).toordinal()


def text(x, y, s, size, fill, anchor="start", weight=400) -> str:
    w = f' font-weight="{weight}"' if weight != 400 else ""
    a = f' text-anchor="{anchor}"' if anchor != "start" else ""
    return f'<text x="{x:g}" y="{y:g}" font-size="{size:g}" fill="{fill}"{a}{w}>{escape(s)}</text>'


def nice_max(v: float) -> float:
    return next((n for n in (1, 2, 5, 10, 20, 25, 30, 40, 50, 60, 80) if v <= n * 0.96), 100)


def short_date(d: dt.date) -> str:
    return f"{d.day} {MONTHS[d.month - 1]}"


def head(w: int, h: int, title: str, desc: str) -> list[str]:
    return [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
            f'aria-labelledby="t d" font-family="{FONT}">', f"<title id=\"t\">{escape(title)}</title>",
            f"<desc id=\"d\">{escape(desc)}</desc>"]


def release_labels(releases: list[tuple[str, str]], px, gap: float) -> list[tuple[str, float, int | None]]:
    """(tag, x, line 0 or 1, or None without a label): the newest release always keeps its label; an
    older one that has no room beside it drops to the second line, or loses the label there too."""
    out, taken = [], [None, None]
    for tag, date in sorted(releases, key=lambda r: r[1], reverse=True):
        x = px(day(date))
        line = next((n for n in (0, 1) if taken[n] is None or taken[n] - x >= gap), None)
        if line is not None:
            taken[line] = x
        out.append((tag, x, line))
    return out[::-1]


def date_axis(d0: int, d1: int, px, y: float, c: dict) -> list[str]:
    d = dt.date.fromordinal(d0)
    ticks = [d] + [dt.date(y, m, 1) for y in range(d.year, dt.date.fromordinal(d1).year + 1) for m in range(1, 13)
                   if d0 + 12 <= dt.date(y, m, 1).toordinal() <= d1 - 3]
    while len(ticks) > 10:  # a long history keeps every second month
        ticks = ticks[:1] + ticks[2::2]
    out = []
    for n, t in enumerate(ticks):
        label = short_date(t) + (f" {t.year}" if n == 0 or t.month == 1 else "")
        out.append(text(px(t.toordinal()), y, label, 12.5, c["soft"], "start" if n == 0 else "middle"))
    return out


def release_marks(releases, d0: int, d1: int, px, left: float, w: int, floor: float, c: dict) -> list[str]:
    """Dashed lines at the releases with their tags above."""
    marks, out = release_labels([r for r in releases if d0 <= day(r[1]) <= d1], px, 44), []
    if marks:
        out.append(text(left - 12, 16, "Releases", 13, c["soft"], "end"))
    for tag, x, line in marks:
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{38 if line else 22}" y2="{floor}" stroke="{c["grid"]}" stroke-width="1" stroke-dasharray="3 4"/>')
        if line is not None:
            edge = x > w - 24
            out.append(text(w if edge else x, 16 + 16 * line, tag, 13, c["ink"], "end" if edge else "middle", 600))
    return out


def progress(rows: list[dict], releases: list[tuple[str, str]], last: str, theme: str) -> str:
    """rows: {title, value, note, color, points: [(iso day, pct)], second: {label, points} or None}."""
    c = THEMES[theme]
    w, top, rh, bottom = 880, 48, 108, 30
    h = top + rh * len(rows) + bottom
    left, right = 350, w - 62
    first = min(p[0] for r in rows for p in r["points"])
    d0, d1 = day(first), max(day(last), day(first) + 1)

    def px(d):
        return left + (right - left) * (d - d0) / (d1 - d0)

    out = head(w, h, "DRIG progress", "; ".join(f"{r['title']}: {r['value']:.1f}%" for r in rows) + f" on {last}")
    floor = top + rh * len(rows)
    out.append(text(0, 16, "Measured " + short_date(dt.date.fromisoformat(last)) + f" {last[:4]}", 13, c["soft"]))
    out += release_marks(releases, d0, d1, px, left, w, floor - 8, c)
    for i, r in enumerate(rows):
        y0 = top + rh * i
        base, high = y0 + rh - 16, y0 + 14
        vmax = nice_max(max(v for _, v in r["points"]))
        col = c[r["color"]]

        def py(v, base=base, high=high, vmax=vmax):
            return base - (base - high) * v / vmax

        if i:
            out.append(f'<line x1="0" x2="{w}" y1="{y0}" y2="{y0}" stroke="{c["grid"]}" stroke-width="1"/>')
        out.append(text(0, y0 + 24, r["title"], 15, c["ink"], weight=600))
        out.append(text(0, y0 + 61, f"{r['value']:.1f}%" if r["value"] < 10 else f"{r['value']:.0f}%", 34, c["ink"], weight=700))
        bx, bw = 100, 210
        out.append(f'<rect x="{bx}" y="{y0 + 45}" width="{bw}" height="8" rx="4" fill="{c["track"]}"/>'
                   f'<rect x="{bx}" y="{y0 + 45}" width="{max(4, bw * r["value"] / 100):.1f}" height="8" rx="4" fill="{col}"/>')
        for k, line in enumerate(r["note"]):
            out.append(text(0, y0 + 80 + 16 * k, line, 12.5, c["soft"]))
        for v in (0, vmax):
            out.append(f'<line x1="{left}" x2="{right}" y1="{py(v):.1f}" y2="{py(v):.1f}" stroke="{c["grid"]}" stroke-width="1"/>')
            out.append(text(right + 10, py(v) + 4, f"{v:g}%", 12, c["soft"]))
        pts = " ".join(f"{px(day(d)):.1f},{py(v):.1f}" for d, v in r["points"])
        x0, x1 = px(day(r["points"][0][0])), px(day(r["points"][-1][0]))
        out.append(f'<polygon fill="{col}" fill-opacity="0.14" points="{x0:.1f},{base:.1f} {pts} {x1:.1f},{base:.1f}"/>')
        out.append(f'<polyline fill="none" stroke="{col}" stroke-width="2.5" stroke-linejoin="round" points="{pts}"/>')
        if r.get("second"):
            s = r["second"]
            out.append(f'<polyline fill="none" stroke="{col}" stroke-width="1.75" stroke-dasharray="2 3" points="'
                       + " ".join(f"{px(day(d)):.1f},{py(v):.1f}" for d, v in s["points"]) + '"/>')
            ld, lv = s["points"][len(s["points"]) * 11 // 20]
            out.append(text(px(day(ld)), py(lv) - 6, s["label"], 12, c["soft"], "middle"))
        out.append(f'<circle cx="{x1:.1f}" cy="{py(r["points"][-1][1]):.1f}" r="4.5" fill="{col}" stroke="{c["surface"]}" stroke-width="2"/>')
    out += date_axis(d0, d1, px, h - 10, c)
    out.append("</svg>")
    return "\n".join(out) + "\n"


def code(bands: list[dict], releases: list[tuple[str, str]], last: str, theme: str) -> str:
    """bands, from the bottom up: {title, color, points: [(iso day, lines)]}, all with the same days."""
    c = THEMES[theme]
    w, h = 880, 262
    left, right, high, base = 350, w - 62, 56, h - 34
    days = [d for d, _ in bands[0]["points"]]
    d0, d1 = day(days[0]), max(day(last), day(days[0]) + 1)
    total = [sum(b["points"][i][1] for b in bands) for i in range(len(days))]
    vmax = next(n * 50_000 for n in range(1, 1000) if max(total) <= n * 50_000 * 0.98)

    def px(d):
        return left + (right - left) * (d - d0) / (d1 - d0)

    def py(v):
        return base - (base - high) * v / vmax

    def thousands(v):
        return f"{v / 1000:,.0f}k" if v else "0"

    out = head(w, h, "Lines of DRIG's own Rust code", f"{total[-1]:,} lines on {last}: "
               + "; ".join(f"{b['title']} {b['points'][-1][1]:,}" for b in bands))
    out.append(text(0, 16, "Measured " + short_date(dt.date.fromisoformat(last)) + f" {last[:4]}", 13, c["soft"]))
    out.append(text(0, high + 16, "Lines of DRIG's own Rust code", 15, c["ink"], weight=600))
    out.append(text(0, high + 55, f"{total[-1]:,}", 34, c["ink"], weight=700))
    for i, b in enumerate(reversed(bands)):
        y = high + 84 + 22 * i
        out.append(f'<rect x="0" y="{y - 11}" width="13" height="13" rx="3" fill="{c[b["color"]]}"/>')
        out.append(text(19, y, f"{b['points'][-1][1]:,}", 13, c["ink"], weight=600))
        out.append(text(76, y, b["title"], 13, c["soft"]))
    step = next(s for s in (50_000, 100_000, 200_000, 500_000, 1_000_000) if vmax / s <= 5)
    grid = [f'<line x1="{left}" x2="{right}" y1="{py(v):.1f}" y2="{py(v):.1f}" stroke="{c["grid"]}" stroke-width="1"/>'
            + text(right + 10, py(v) + 4, thousands(v), 12, c["soft"]) for v in range(0, vmax + 1, step)]
    out += grid
    under = [0] * len(days)
    for b in bands:
        over = [u + v for u, (_, v) in zip(under, b["points"])]
        up = [f"{px(day(d)):.1f},{py(v):.1f}" for d, v in zip(days, over)]
        down = [f"{px(day(d)):.1f},{py(v):.1f}" for d, v in zip(days, under)]
        out.append(f'<polygon fill="{c[b["color"]]}" stroke="{c["surface"]}" stroke-width="1" points="{" ".join(up + down[::-1])}"/>')
        under = over
    out += release_marks(releases, d0, d1, px, left, w, base, c)
    out += date_axis(d0, d1, px, h - 10, c)
    out.append("</svg>")
    return "\n".join(out) + "\n"


def features(groups: list[dict], total: dict, theme: str) -> str:
    """groups: {title, items, working, partial, missing, pct}, drawn best first."""
    c = THEMES[theme]
    w, top, rh = 880, 44, 30
    h = top + rh * len(groups) + 8
    left, right = 280, w - 110
    out = head(w, h, "Original features by group", "; ".join(f"{g['title']}: {g['pct']:.0f}%" for g in groups))
    x = 0
    for label, col, n in (("working", c["blue"], total["working"]), ("partly working", c["half"], total["partial"]),
                          ("missing", c["track"], total["missing"])):
        out.append(f'<rect x="{x}" y="6" width="13" height="13" rx="3" fill="{col}"/>')
        out.append(text(x + 19, 17, f"{n} {label}", 13, c["ink"]))
        x += 150
    for i, g in enumerate(sorted(groups, key=lambda g: (-g["pct"], g["title"]))):
        y = top + rh * i
        out.append(text(0, y + 15, g["title"], 14, c["ink"]))
        unit = (right - left) / g["items"]
        x = left
        for key, col in (("working", c["blue"]), ("partial", c["half"]), ("missing", c["track"])):
            if g[key]:
                out.append(f'<rect x="{x:.1f}" y="{y + 2}" width="{unit * g[key] - 2:.1f}" height="17" rx="3" fill="{col}"/>')
                x += unit * g[key]
        out.append(text(right + 10, y + 15, f"{g['pct']:.0f}%", 14, c["ink"], weight=600))
        out.append(text(w, y + 15, f"of {g['items']}", 12.5, c["soft"], "end"))
    out.append("</svg>")
    return "\n".join(out) + "\n"
