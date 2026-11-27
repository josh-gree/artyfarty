"""Parameter space, palettes and the universe sampler.

Ported from ``lazurus-image/sketch.js``. ``sample_universe(n)`` is a pure function of ``n``; numbering does not
match the JS gallery.
"""

from __future__ import annotations

import colorsys
import random
from dataclasses import dataclass, field
from typing import Any

Color = tuple[int, int, int]

# Each palette has 11 slots in a fixed semantic order:
# 0 red, 1 vermilion, 2 maroon, 3 deep blue, 4 light blue, 5 orange,
# 6 yellow, 7 green, 8 teal, 9 pink, 10 purple
PALETTES: dict[str, list[Color]] = {
    "marker": [(184, 46, 38), (200, 68, 42), (146, 34, 58), (52, 96, 178), (84, 138, 210), (218, 114, 44), (230, 186, 56), (114, 162, 62), (44, 140, 138), (208, 74, 142), (122, 64, 168)],
    "bauhaus": [(206, 40, 34), (222, 70, 30), (150, 28, 30), (24, 64, 160), (40, 110, 200), (232, 120, 20), (244, 196, 24), (30, 30, 30), (24, 64, 160), (206, 40, 34), (244, 196, 24)],
    "earth": [(170, 74, 48), (190, 104, 60), (112, 52, 40), (70, 90, 100), (118, 136, 132), (196, 132, 64), (208, 172, 92), (112, 124, 64), (78, 110, 92), (176, 104, 96), (110, 80, 96)],
    "ocean": [(60, 90, 150), (40, 120, 170), (20, 50, 100), (30, 80, 160), (110, 170, 220), (40, 150, 170), (160, 210, 210), (60, 150, 120), (20, 120, 130), (120, 110, 190), (70, 60, 140)],
    "neon": [(255, 40, 90), (255, 90, 40), (220, 20, 120), (40, 80, 255), (0, 190, 255), (255, 140, 0), (255, 230, 0), (60, 230, 90), (0, 220, 190), (255, 60, 200), (150, 60, 255)],
    "riso": [(255, 72, 110), (255, 108, 80), (200, 50, 110), (0, 120, 191), (90, 170, 230), (255, 128, 64), (255, 232, 0), (0, 169, 92), (0, 131, 138), (255, 72, 176), (118, 91, 167)],
    "pastel": [(232, 140, 140), (240, 168, 128), (200, 130, 160), (130, 160, 220), (160, 200, 236), (244, 190, 140), (244, 224, 150), (170, 210, 150), (140, 200, 196), (236, 160, 200), (180, 160, 220)],
    "sunset": [(220, 60, 50), (236, 96, 48), (160, 30, 60), (120, 50, 120), (200, 90, 140), (244, 140, 50), (250, 200, 80), (230, 120, 90), (180, 70, 100), (240, 110, 130), (100, 40, 110)],
    "forest": [(150, 60, 40), (180, 100, 50), (90, 40, 30), (40, 80, 70), (90, 130, 110), (190, 140, 60), (210, 190, 110), (70, 120, 50), (40, 100, 80), (150, 110, 80), (90, 90, 60)],
}
INKS: dict[str, Color] = {
    "black": (28, 30, 34), "navy": (22, 34, 78), "sepia": (72, 46, 30), "graphite": (78, 80, 86),
    "oxblood": (86, 20, 28), "forest": (20, 52, 36), "chalk": (232, 228, 214),
}
PAPERS: dict[str, Color] = {
    "cream": (234, 231, 218), "white": (245, 244, 240), "kraft": (204, 180, 144), "grey": (206, 206, 202),
    "blush": (238, 222, 214), "mint": (222, 234, 224), "night": (30, 32, 40),
}


@dataclass(frozen=True)
class Param:
    key: str
    group: str
    kind: str  # 'num' | 'int' | 'enum'
    default: Any
    desc: str
    range: tuple[float, float] | None = None
    options: tuple[str, ...] = field(default=())
    late: bool = False  # sampled after everything else (keeps older samples stable)


def _p(key, group, kind, default, rng_or_opts, desc, late=False) -> Param:
    if kind == "enum":
        return Param(key, group, kind, default, desc, options=tuple(rng_or_opts), late=late)
    return Param(key, group, kind, default, desc, range=tuple(rng_or_opts), late=late)


PARAM_SPACE: list[Param] = [
    # Grid
    _p("cols", "Grid", "int", 10, (4, 18), "Columns in the grid"),
    _p("rows", "Grid", "int", 10, (4, 18), "Rows in the grid"),
    _p("cellFill", "Grid", "num", 141 / 156, (0.6, 1.15), "Cell size relative to pitch (gutter)"),
    _p("rings", "Grid", "int", 5, (2, 9), "Concentric rings per cell"),
    _p("innerSize", "Grid", "num", 33 / 141, (0.05, 0.6), "Size of innermost ring (fraction of cell)"),
    _p("sides", "Grid", "int", 4, (3, 7), "Polygon sides of each ring"),
    # Field
    _p("field", "Field", "enum", "corner", ("corner", "radial", "linear"), "Shape of the order→chaos gradient"),
    _p("focusX", "Field", "num", 1, (0, 1), "Horizontal position of the chaos focus"),
    _p("focusY", "Field", "num", 1, (0, 1), "Vertical position of the chaos focus"),
    _p("fieldAngle", "Field", "num", 0.785, (0, 6.283), "Direction of a linear gradient (rad)"),
    _p("disorder", "Field", "num", 1, (0.2, 1.8), "Overall geometric disorder gain"),
    _p("chaosStart", "Field", "num", 0.28, (0.0, 0.7), "Where the polychrome phase transition starts"),
    _p("chaosEnd", "Field", "num", 0.58, (0.1, 1.0), "Where the polychrome phase transition completes"),
    # Geometry
    _p("drift", "Geometry", "num", 1, (0, 2.5), "Cell and ring position drift"),
    _p("rotation", "Geometry", "num", 1, (0, 2.5), "Ring rotation under disorder"),
    _p("cornerJitter", "Geometry", "num", 1, (0, 2.5), "Independent vertex jitter"),
    _p("overshoot", "Geometry", "num", 1, (0, 3), "Line overshoot past corners"),
    _p("triangles", "Geometry", "num", 1, (0, 3), "Emergence of reduced-side inner rings"),
    _p("shatter", "Geometry", "num", 1, (0, 1.6), "Rings breaking into shards in the chaos core"),
    _p("extras", "Geometry", "num", 1, (0, 3), "Extra overlapping polygons in chaotic cells"),
    # Stroke
    _p("weightMin", "Stroke", "num", 7.8, (2, 14), "Stroke weight in the calm region"),
    _p("weightMax", "Stroke", "num", 17.5, (6, 32), "Stroke weight in the chaotic region"),
    _p("taper", "Stroke", "num", 1, (0, 1.5), "Spindle taper at stroke ends"),
    _p("wobble", "Stroke", "num", 1, (0, 4), "Hand tremor / bowing of lines"),
    _p("opacity", "Stroke", "num", 1, (0.35, 1.6), "Marker ink density"),
    _p("bristle", "Stroke", "num", 1, (0, 3), "Bristle rib texture strength"),
    _p("specks", "Stroke", "num", 1, (0, 5), "Splatter specks along strokes"),
    # Colour
    _p("palette", "Colour", "enum", "marker", tuple(PALETTES), "Pigment set"),
    _p("hueShift", "Colour", "num", 0, (-180, 180), "Rotate palette hue (deg)"),
    _p("saturation", "Colour", "num", 1, (0, 1.5), "Palette saturation multiplier"),
    _p("colorAmount", "Colour", "num", 1, (0, 2), "How readily rings take colour vs ink"),
    _p("calmAccent", "Colour", "num", 0.54, (0, 1), "Chance a calm cell gets an accent ring"),
    _p("ink", "Colour", "enum", "black", tuple(INKS), "Structural ink colour"),
    _p("paper", "Colour", "enum", "cream", tuple(PAPERS), "Paper tone"),
    # Overlay
    _p("nest", "Overlay", "int", 56, (0, 160), "Shatter-nest stroke count"),
    _p("midStrokes", "Overlay", "int", 4, (0, 4), "Mid-field intruder strokes"),
    _p("heroes", "Overlay", "num", 1, (0, 3), "Giant sweeping hero strokes (multiplier)"),
    _p("heroWidth", "Overlay", "num", 1, (0.3, 2), "Hero stroke width"),
    _p("spread", "Overlay", "num", 1, (0.5, 1.6), "Spatial spread of the overlay explosion"),
    # Surface
    _p("haze", "Surface", "num", 1, (0, 3), "Translucent pastel haze facets"),
    _p("mottle", "Surface", "num", 1, (0, 4), "Paper mottling"),
    _p("grain", "Surface", "num", 1, (0, 4), "Final film grain"),
    # Frame
    _p("border", "Frame", "num", 200, (140, 320), "Border width on all four sides (px at full size)", late=True),
    _p("bleed", "Frame", "num", 0.5, (0, 0.85), "How far marks may push into the border (fraction of border)", late=True),
]

DEFAULT_PARAMS: dict[str, Any] = {d.key: d.default for d in PARAM_SPACE}
_KEYS = set(DEFAULT_PARAMS)


def resolve_params(overrides: dict[str, Any] | None = None) -> dict[str, Any]:
    """Merge overrides over the defaults, rejecting unknown keys."""
    overrides = dict(overrides or {})
    unknown = set(overrides) - _KEYS
    if unknown:
        raise ValueError(f"unknown parameter(s): {', '.join(sorted(unknown))}")
    return {**DEFAULT_PARAMS, **overrides}


def build_palette(p: dict[str, Any]) -> list[Color]:
    base = PALETTES.get(p["palette"], PALETTES["marker"])
    if p["hueShift"] == 0 and p["saturation"] == 1:
        return list(base)
    out = []
    for r, g, b in base:
        h, l, s = colorsys.rgb_to_hls(r / 255, g / 255, b / 255)
        h = (h + p["hueShift"] / 360) % 1
        s = min(1.0, s * p["saturation"])
        out.append(tuple(round(c * 255) for c in colorsys.hls_to_rgb(h, l, s)))
    return out


# ------------------------------------------------------------ universe sampler
def sample_universe(n: int, mutate: float = 0.55) -> dict[str, Any]:
    """Draw a coherent point from the parameter universe for sample number ``n``."""
    rnd = random.Random(n).random
    p = dict(DEFAULT_PARAMS)

    def sample_one(d: Param) -> None:
        if d.kind == "enum":
            p[d.key] = d.options[int(rnd() * len(d.options))]
        else:
            lo, hi = d.range
            v = lo + rnd() * (hi - lo)
            p[d.key] = int(round(v)) if d.kind == "int" else round(v, 3)

    for d in PARAM_SPACE:
        if d.late:
            continue
        if rnd() > mutate:
            continue
        sample_one(d)
    if rnd() < 0.5:
        p["rows"] = p["cols"]
    if p["weightMax"] < p["weightMin"]:
        p["weightMin"], p["weightMax"] = p["weightMax"], p["weightMin"]
    if p["chaosEnd"] < p["chaosStart"] + 0.05:
        p["chaosEnd"] = round(p["chaosStart"] + 0.05 + rnd() * 0.3, 3)
    if p["paper"] == "night":
        p["ink"] = "chalk"
    elif p["ink"] == "chalk":
        p["ink"] = "black"
    for d in PARAM_SPACE:
        if d.late and rnd() <= mutate:
            sample_one(d)
    return p
