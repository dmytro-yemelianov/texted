# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.69.1", "numpy==2.5.5", "shapely==2.2.0", "brotli==1.2.0", "uharfbuzz==0.57.0"]
# ///
"""Build the Suviy handwriting as an OpenType font.

    cargo run -q -p texted-app --example handwriting_font_source > target/handwriting.json
    uv run scripts/build_handwriting_font.py target/handwriting.json target/Suviy-Regular.otf

A WOFF2 for web pages is written beside the OTF.

The editor's own pen strokes become outlines. Joins, alternating letter forms and digits
that look at their neighbours are contextual alternates (`calt`).
"""

import json
import math
import os
import sys
from concurrent.futures import ProcessPoolExecutor

os.environ.setdefault("OMP_NUM_THREADS", "1")  # one thread per worker process
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
import numpy as np
import shapely
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.t2CharStringPen import T2CharStringPen

FAMILY = "Suviy"
VERSION = "1.000"
# The editor's letters are small for their em; a font sits beside others in the same line.
SCALE = 1.2
BASELINE, LINE, X_HEIGHT, CAP_HEIGHT = (round(v * SCALE) for v in (760, 1120, 370, 650))
SLANT = 0.24
STRESS = "uni0301"
VOWELS = "аеєиіїоуюяыэАЕЄИІЇОУЮЯЫЭ"
WRITINGS = 4
TOLERANCE = 0.6
CORNER = math.radians(35)


def outline(strokes):
    """The union of round nibs swept along every stroke, as closed rings."""
    turns = np.linspace(0, 2 * math.pi, 32, endpoint=False)
    circle = np.stack([np.cos(turns), np.sin(turns)], 1)
    dabs = []
    for stroke in strokes:
        s = np.array(stroke) * SCALE
        s[:, 1] = BASELINE - s[:, 1]
        rings = s[:, None, :2] + circle[None] * s[:, None, 2:]
        pairs = np.concatenate([rings[:-1], rings[1:]], 1) if len(s) > 1 else rings
        dabs.append(shapely.convex_hull(shapely.multipoints(pairs)))
    ink = shapely.union_all(np.concatenate(dabs)).simplify(0.15)
    parts = ink.geoms if ink.geom_type == "MultiPolygon" else [ink]
    rings = []
    for part in parts:
        if part.area < 20:
            continue
        part = shapely.geometry.polygon.orient(part, 1)
        rings.append(np.array(part.exterior.coords)[:-1])
        # Slits narrower than the eye can see only add points.
        rings += [np.array(r.coords)[:-1] for r in part.interiors if shapely.Polygon(r).area > 12]
    return rings


def unit(v):
    return v / max(np.hypot(*v), 1e-9)


def fit(points, start, end, out, depth=0):
    """Schneider's curve fitting: split until a cubic stays within the tolerance."""
    a, d = points[0], points[-1]
    chord = np.hypot(*(d - a))
    if len(points) == 2:
        out.append((a + start * chord / 3, d + end * chord / 3, d))
        return
    steps = np.hypot(*np.diff(points, axis=0).T)
    t = np.concatenate([[0], np.cumsum(steps)]) / steps.sum()
    for _ in range(5):
        b = np.stack([(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t**2 * (1 - t), t**3], 1)
        left, right = b[:, 1:2] * start, b[:, 2:3] * end
        rest = points - np.outer(b[:, 0] + b[:, 1], a) - np.outer(b[:, 2] + b[:, 3], d)
        ll, lr, rr = np.sum(left * left), np.sum(left * right), np.sum(right * right)
        l, r = np.sum(left * rest), np.sum(right * rest)
        det = ll * rr - lr * lr
        reach = np.array([l * rr - r * lr, r * ll - l * lr]) / det if det > 1e-9 else np.zeros(2)
        if reach.min() < chord * 1e-3 or reach.max() > steps.sum() * 1.5:
            reach = np.full(2, chord / 3)
        c = np.array([a, a + start * reach[0], d + end * reach[1], d])
        off = b @ c - points
        errors = np.hypot(*off.T)
        if errors.max() < TOLERANCE:
            out.append((c[1], c[2], d))
            return
        if errors.max() > 6 * TOLERANCE:
            break  # too far off for a better parameter to help
        # One Newton step towards the nearest point on the curve.
        first = 3 * np.stack([(1 - t) ** 2, 2 * t * (1 - t), t**2], 1) @ np.diff(c, axis=0)
        second = 6 * np.stack([1 - t, t], 1) @ np.diff(c, 2, axis=0)
        below = np.sum(first**2 + off * second, 1)
        below[np.abs(below) < 1e-9] = np.inf
        t = t - np.sum(off * first, 1) / below
        t = np.maximum.accumulate(np.clip(t, 0, 1))
        t[0], t[-1] = 0, 1
    split = int(np.clip(errors.argmax(), 1, len(points) - 2))
    along = unit(points[split + 1] - points[split - 1])
    fit(points[: split + 1], start, -along, out, depth + 1)
    fit(points[split:], along, end, out, depth + 1)


def curves(ring):
    """A ring as a start point and cubic segments, sharp only where the ink is."""
    ahead = np.roll(ring, -1, 0) - ring
    behind = ring - np.roll(ring, 1, 0)
    turn = np.arctan2(
        behind[:, 0] * ahead[:, 1] - behind[:, 1] * ahead[:, 0], np.sum(behind * ahead, 1)
    )
    corners = list(np.flatnonzero(np.abs(turn) > CORNER))
    smooth = not corners
    corners = corners or [int(ring[:, 0].argmin())]
    out = []
    for i, here in enumerate(corners):
        end = corners[(i + 1) % len(corners)]
        end += len(ring) if end <= here else 0
        run = ring[np.arange(here, end + 1) % len(ring)]
        if smooth:
            along = unit(ring[(here + 1) % len(ring)] - ring[here - 1])
            fit(run, along, -along, out)
        else:
            fit(run, unit(run[1] - run[0]), unit(run[-2] - run[-1]), out)
    return ring[corners[0]], out


def draw(job):
    name, width, strokes = job
    pen = T2CharStringPen(width, None)
    for ring in outline(strokes):
        start, segments = curves(ring)
        pen.moveTo(tuple(start))
        for segment in segments:
            pen.curveTo(*map(tuple, segment))
        pen.closePath()
    return name, pen.getCharString()


def glyph_name(ch, drawing):
    name = f"uni{ord(ch):04X}"
    tags = "n" if drawing["among"] else ""
    tags += str(drawing["writing"]) if drawing["writing"] else ""
    tags += f"_from{drawing['entry']}" if drawing["entry"] else ""
    tags += f"_to{drawing['exit']}" if drawing["exit"] else ""
    return f"{name}.{tags}" if tags else name


def features(letters, bounds):
    """Which writing of a letter goes where. The order of the three steps matters."""
    named = {}
    for letter in letters:
        for d in letter["drawings"]:
            key = (letter["ch"], d["among"], d["writing"], d["entry"], d["exit"])
            named[key] = glyph_name(letter["ch"], d)
    chars = [l["ch"] for l in letters]
    group = lambda names: "[" + " ".join(names) + "]"
    writings = range(WRITINGS)

    # 1. Move through the writings. How far depends on the letter before, so the rhythm
    #    does not repeat, and it is never zero, so a doubled letter always differs.
    vary = []
    first = group(named[c, False, 0, None, None] for c in chars)
    for now in writings:
        for step in (1, 3):
            after = (now + step) % WRITINGS
            if after == 0:
                continue
            before = group(
                named[c, False, now, None, None] for c in chars if (1, 3)[ord(c) * 7 // 3 % 2] == step
            )
            into = group(named[c, False, after, None, None] for c in chars)
            vary += [f"sub {before} {first}' by {into};", f"sub {before} space {first}' by {into};"]

    # 2. Digits beside other digits take plainer forms.
    digits = [c for c in chars if c in "0123456789"]
    alone = group(named[c, False, w, None, None] for w in writings for c in digits)
    among = group(named[c, True, w, None, None] for w in writings for c in digits)
    either = group([alone[1:-1], among[1:-1]])
    numbers = [f"sub {either} {alone}' by {among};", f"sub {alone}' {alone} by {among};"]

    # 3. A letter reaches for the next one, and that one accepts exactly the join it is given.
    def entering(kinds):
        return group(
            named[l["ch"], False, w, None, None]
            for l in letters if l["entry"] in kinds for w in writings
        )

    leave = []
    for kinds, join, into in [
        (("base",), "middle", ("middle",)),
        (("base",), "loop", ("loop",)),
        (("high", "high-low"), "high", ("middle",)),
        (("high", "high-low"), "drop", ("loop",)),
        (("base", "high-low"), "low", ("low",)),
    ]:
        keys = [(l["ch"], False, w) for l in letters if l["exit"] in kinds for w in writings]
        plain = group(named[*k, None, None] for k in keys)
        reaching = group(named[*k, None, join] for k in keys)
        leave.append(f"sub {plain}' {entering(into)} by {reaching};")
    arrive = []
    for join in ("low", "middle", "loop", "high", "drop"):
        before = group(n for k, n in named.items() if k[4] == join)
        keys = [k for k in named if k[3] == join]
        plain = group(named[*k[:3], None, k[4]] for k in keys)
        arrive.append(f"sub {before} {plain}' by {group(named[k] for k in keys)};")

    steps = {"vary": vary, "numbers": numbers, "leave": leave, "arrive": arrive}
    lookups = "\n".join(
        f"lookup {name} {{\nlookupflag IgnoreMarks;\n" + "\n".join(rules) + f"\n}} {name};" for name, rules in steps.items()
    )
    systems = "\n".join(f"languagesystem {s} dflt;" for s in ("DFLT", "latn", "cyrl"))
    used = " ".join(f"lookup {name};" for name in steps)
    # A stress mark sits over the middle of its vowel, whichever writing was chosen.
    stress = [f"markClass {STRESS} <anchor 0 {X_HEIGHT}> @stress;", "feature mark {"]
    for (ch, *_), name in named.items():
        if ch in VOWELS:
            left, _, right, top = bounds[f"uni{ord(ch):04X}"]
            x = round((left + right) / 2 + SLANT * top / 4)
            stress.append(f"pos base {name} <anchor {x} {round(top)}> mark @stress;")
    stress.append("} mark;")
    return f"{systems}\n{lookups}\nfeature calt {{ {used} }} calt;\n" + "\n".join(stress)


def build(source, target, only=None):
    with open(source) as file:
        data = json.load(file)
    letters = [l for l in data["letters"] if not only or l["ch"] in only]
    # Words end in a stroke that reaches into the space, so it is wider than the editor's.
    space = round(data["space"] * SCALE) + 80
    box = [[[60, 200, 12], [60, 760, 12], [340, 760, 12], [340, 200, 12], [60, 200, 12]]]
    rise = BASELINE / SCALE - X_HEIGHT / SCALE
    accent = [[[-6, rise - 55, 17], [22, rise - 95, 16], [58, rise - 140, 14]]]
    jobs = [(".notdef", 480, box), (STRESS, 0, accent)]
    widths = {".notdef": 480, "space": space, STRESS: 0}
    cmap = {0x20: "space", 0xA0: "space", 0x301: STRESS}
    for letter in letters:
        cmap[ord(letter["ch"])] = f"uni{ord(letter['ch']):04X}"
        for d in letter["drawings"]:
            name = glyph_name(letter["ch"], d)
            widths[name] = round(letter["width"] * SCALE)
            jobs.append((name, widths[name], d["strokes"]))
    with ProcessPoolExecutor(max(1, min(6, (os.cpu_count() or 2) // 2))) as pool:
        drawn = dict(pool.map(draw, jobs, chunksize=64))
    drawn["space"] = T2CharStringPen(space, None).getCharString()
    order = [".notdef", "space"] + [j[0] for j in jobs[1:]]
    drawn = {name: drawn[name] for name in order}

    font = FontBuilder(1000, isTTF=False)
    font.setupGlyphOrder(order)
    font.setupCharacterMap(cmap)
    ps = f"{FAMILY}-Regular"
    rights = "Copyright 2026 The Suviy Project Authors (https://github.com/dmytro-yemelianov/texted)"
    font.setupCFF(ps, {"FullName": FAMILY, "FamilyName": FAMILY, "Notice": rights}, drawn, {})
    bounds = {name: glyph.calcBounds(None) or (0, 0, 0, 0) for name, glyph in drawn.items()}
    font.setupHorizontalMetrics({n: (widths[n], round(bounds[n][0])) for n in order})
    font.setupHorizontalHeader(ascent=BASELINE, descent=BASELINE - LINE, lineGap=0)
    font.setupNameTable(
        {
            "copyright": rights,
            "familyName": FAMILY,
            "styleName": "Regular",
            "uniqueFontIdentifier": f"{VERSION};{ps}",
            "fullName": FAMILY,
            "version": f"Version {VERSION}",
            "psName": ps,
            "licenseDescription": "This Font Software is licensed under the SIL Open Font "
            "License, Version 1.1. This license is available with a FAQ at: "
            "https://openfontlicense.org",
            "licenseInfoURL": "https://openfontlicense.org",
        }
    )
    font.setupOS2(
        sTypoAscender=BASELINE, sTypoDescender=BASELINE - LINE, sTypoLineGap=0,
        usWinAscent=max(BASELINE, math.ceil(max(b[3] for b in bounds.values()))),
        usWinDescent=max(LINE - BASELINE, math.ceil(-min(b[1] for b in bounds.values()))),
        sxHeight=X_HEIGHT, sCapHeight=CAP_HEIGHT, usWeightClass=400, fsType=0,
        fsSelection=0x40 | 0x80, version=4, achVendID="SUVI",
    )
    font.font["head"].fontRevision = float(VERSION)
    font.addOpenTypeFeatures(features(letters, bounds))
    font.font["OS/2"].recalcUnicodeRanges(font.font)
    font.font["OS/2"].recalcCodePageRanges(font.font)
    font.setupPost(keepGlyphNames=False, underlinePosition=-120, underlineThickness=36)
    font.save(target)
    web = os.path.splitext(target)[0] + ".woff2"
    font.font.flavor = "woff2"
    font.font.save(web)
    check(target, letters)
    sizes = " + ".join(f"{os.path.getsize(f) // 1024} KB" for f in (target, web))
    print(f"{target}: {len(order)} glyphs, {len(cmap)} characters, {sizes}")


def check(path, letters):
    """Shape text the way an application does and make sure the rules took hold."""
    import uharfbuzz as hb

    font = hb.Font(hb.Face(hb.Blob.from_file_path(path)))
    names = [".notdef", "space", STRESS] + [glyph_name(l["ch"], d) for l in letters for d in l["drawings"]]

    def shape(text):
        buffer = hb.Buffer()
        buffer.add_str(text)
        buffer.guess_segment_properties()
        hb.shape(font, buffer)
        return [names[g.codepoint] for g in buffer.glyph_infos]

    kinds = {l["ch"]: l for l in letters}
    joinable = [c for c in kinds if kinds[c]["entry"] != "fresh"]
    for a in kinds:
        for b in joinable:
            pair = shape(a + b)
            out, into = kinds[a]["exit"], kinds[b]["entry"]
            join = {
                ("base", "middle"): "middle", ("base", "loop"): "loop", ("base", "low"): "low",
                ("high", "middle"): "high", ("high", "loop"): "drop",
                ("high-low", "middle"): "high", ("high-low", "loop"): "drop",
                ("high-low", "low"): "low",
            }.get((out, into))
            left = pair[0].partition("_to")[2] or None
            right = pair[1].partition("_from")[2] or None
            assert (left, right) == (join, join), (a + b, pair)
    for ch in joinable:
        four = [n.partition(".")[2].partition("_")[0] for n in shape(ch * 4)]
        assert len(set(four)) == WRITINGS, (ch, four)
    if {"м", "а"} <= kinds.keys():
        plain = shape("мама")
        stressed = shape("ма\u0301ма")
        assert [n for n in stressed if n != STRESS] == plain and len(stressed) == 5, stressed
    assert [".n" in n for n in shape("7 25")] == [False, False, True, True]


if __name__ == "__main__":
    build(*sys.argv[1:4])
