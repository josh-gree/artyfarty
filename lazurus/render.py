"""Renderer: a Schotter-inspired grid of concentric hand-drawn polygons that
thickens, distorts, gains colour and shatters into a polychrome nest overlaid
with sweeping bristled marker strokes.

Port of ``lazurus-image/sketch.js`` (framed layout) with three deliberate
changes:

* each layer draws from its own RNG stream, so changing one parameter only
  reshuffles the layer it affects;
* overlay gestures (nest, mid strokes, heroes, haze) are authored in the
  original reference frame and mapped onto the *current grid footprint*, so
  they stay on the chaotic cells for any border / grid size;
* stroke lengths and widths scale with the cell / grid size.
"""

from __future__ import annotations

import math
import random
from pathlib import Path
from typing import Any

import numpy as np
import skia

from .noise import Perlin
from .params import INKS, PAPERS, Color, build_palette, resolve_params

W, H = 1710, 1696
REF_CELL = 141
# Reference-frame grid footprint the overlays were authored against.
LEG_X0, LEG_Y0, LEG_SPAN = 44, 39, 1545
ANCHOR = 1290  # reference chaos-nest centre
AX, AY = (ANCHOR - LEG_X0) / LEG_SPAN, (ANCHOR - LEG_Y0) / LEG_SPAN

EDGE_COLORS = [0, 0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 9, 10, 10]
NEST_COLORS = [0, 0, 1, 1, 2, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8, 8, 9, 9, 9, 10, 10]
TL_WARM_COLORS = [0, 0, 0, 1]
TL_ACCENT_COLORS = [0, 0, 0, 0, 1, 1, 2, 3, 6, 8]
HAZE_COLS = [(122, 162, 202), (148, 170, 200), (170, 146, 192), (216, 174, 144),
             (140, 182, 176), (206, 158, 172), (182, 188, 174)]

PI, TWO_PI, HALF_PI = math.pi, 2 * math.pi, math.pi / 2


def constrain(v: float, lo: float, hi: float) -> float:
    return lo if v < lo else hi if v > hi else v


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def smoothstep(e0: float, e1: float, x: float) -> float:
    t = constrain((x - e0) / (e1 - e0), 0, 1) if e1 != e0 else float(x >= e0)
    return t * t * (3 - 2 * t)


def clip_seg(x1, y1, x2, y2, r):
    """Liang–Barsky: clip a segment to rect (x0, y0, x1, y1), or None."""
    dx, dy = x2 - x1, y2 - y1
    t0, t1 = 0.0, 1.0
    for p, q in ((-dx, x1 - r[0]), (dx, r[2] - x1), (-dy, y1 - r[1]), (dy, r[3] - y1)):
        if p == 0:
            if q < 0:
                return None
            continue
        t = q / p
        if p < 0:
            if t > t1:
                return None
            t0 = max(t0, t)
        else:
            if t < t0:
                return None
            t1 = min(t1, t)
    return x1 + t0 * dx, y1 + t0 * dy, x1 + t1 * dx, y1 + t1 * dy


def _stream(seed: int, k: int) -> random.Random:
    return random.Random(seed * 1_000_003 + k * 7919)


class Renderer:
    def __init__(self, params: dict[str, Any] | None, seed: int):
        P = self.P = resolve_params(params)
        self.seed = seed
        self.noise = Perlin(seed)
        self.palette = build_palette(P)
        self.ink: Color = INKS.get(P["ink"], INKS["black"])
        self.paper: Color = PAPERS.get(P["paper"], PAPERS["cream"])

        cols = self.cols = max(1, int(P["cols"]))
        rows = self.rows = max(1, int(P["rows"]))
        b = P["border"]
        span_x, span_y = W - 2 * b, H - 2 * b
        pitch = min(span_x / (cols - 1 + P["cellFill"]), span_y / (rows - 1 + P["cellFill"]))
        cell = self.cell = pitch * P["cellFill"]
        self.cs = cell / REF_CELL
        self.pitch_x = (span_x - cell) / (cols - 1) if cols > 1 else 0.0
        self.pitch_y = (span_y - cell) / (rows - 1) if rows > 1 else 0.0
        self.gx0 = b if cols > 1 else (W - cell) / 2
        self.gy0 = b if rows > 1 else (H - cell) / 2

        e = b * (1 - P["bleed"])
        self.safe = (e, e, W - e, H - e)

        def gin(k):
            return (b + cell * k, b + cell * k, W - b - cell * k, H - b - cell * k)

        self.bounds = {"cell": gin(0.23), "ring": gin(0.2), "poly": self.safe, "shard_pt": self.safe,
                       "shard_end": self.safe, "extra": gin(0.3), "shard_c": gin(0.33)}

        # Overlay transform: reference-frame coords -> current grid footprint,
        # mirrored toward whichever corner the field focus points at.
        fx, fy = P["focusX"], P["focusY"]
        if P["field"] == "linear":
            fx = 0.5 + 0.5 * math.cos(P["fieldAngle"])
            fy = 0.5 + 0.5 * math.sin(P["fieldAngle"])
        self.fp_x0, self.fp_y0 = self.gx0, self.gy0
        self.fp_w = (cols - 1) * self.pitch_x + cell
        self.fp_h = (rows - 1) * self.pitch_y + cell
        self.ov_ax, self.ov_ay = lerp(1 - AX, AX, fx), lerp(1 - AY, AY, fy)
        self.ov_sx = (1 if fx >= 0.5 else -1) * P["spread"]
        self.ov_sy = (1 if fy >= 0.5 else -1) * P["spread"]
        self.L = min(self.fp_w, self.fp_h) / LEG_SPAN  # overlay length scale

        self.rng = random.Random(0)
        self.canvas: skia.Canvas | None = None
        self.paint = skia.Paint(AntiAlias=True)
        self.stroke_paint = skia.Paint(AntiAlias=True, Style=skia.Paint.kStroke_Style,
                                       StrokeCap=skia.Paint.kRound_Cap)

    # ------------------------------------------------------------ mapping
    def mx(self, x: float) -> float:
        g = (x - LEG_X0) / LEG_SPAN
        return self.fp_x0 + (self.ov_ax + (g - AX) * self.ov_sx) * self.fp_w

    def my(self, y: float) -> float:
        g = (y - LEG_Y0) / LEG_SPAN
        return self.fp_y0 + (self.ov_ay + (g - AY) * self.ov_sy) * self.fp_h

    # ------------------------------------------------------------ fields
    def field_uv(self, c: int, r: int) -> tuple[float, float]:
        P = self.P
        cu = c / (self.cols - 1) if self.cols > 1 else 0.5
        cv = r / (self.rows - 1) if self.rows > 1 else 0.5
        if P["field"] == "radial":
            d = math.hypot(cu - P["focusX"], cv - P["focusY"])
            dmax = math.hypot(max(P["focusX"], 1 - P["focusX"]), max(P["focusY"], 1 - P["focusY"])) or 1
            t = 1 - d / dmax
            return t, t
        if P["field"] == "linear":
            ca, sa = math.cos(P["fieldAngle"]), math.sin(P["fieldAngle"])
            t = 0.5 + ((cu - 0.5) * ca + (cv - 0.5) * sa) / (abs(ca) + abs(sa))
            return t, t
        u = cu if P["focusX"] == 1 else 1 - abs(cu - P["focusX"])
        v = cv if P["focusY"] == 1 else 1 - abs(cv - P["focusY"])
        return u, v

    def geom_disorder(self, u: float, v: float) -> float:
        u, v = max(u, 0.0), max(v, 0.0)
        d = 0.56 * u ** 1.2 + 0.56 * v ** 1.2 + 0.38 * (u * v) ** 0.95
        return constrain(d * self.P["disorder"], 0, 1)

    def chaos_core(self, u: float, v: float) -> float:
        return smoothstep(self.P["chaosStart"], self.P["chaosEnd"], max(u, 0.0) * max(v, 0.0) ** 1.35)

    def pick_color(self, u, v, x, y, allow_black=True, in_nest=False) -> Color:
        rnd, P = self.rng, self.P
        core = self.chaos_core(u, v)
        edge = 0.5 * (u + v)
        if allow_black:
            p_color = constrain((0.18 + 0.36 * max(edge, 0) ** 1.1 + 0.58 * core) * P["colorAmount"], 0, 0.96)
            if rnd.random() > p_color:
                return self.ink
        if u + v < 0.55:
            return self.palette[rnd.choice(TL_ACCENT_COLORS)]
        pool = NEST_COLORS if in_nest else EDGE_COLORS
        if rnd.random() < 0.24:
            idx = int(self.noise(x * 0.0026 + 13, y * 0.0026 + 29) * len(pool))
            return self.palette[pool[constrain(idx, 0, len(pool) - 1)]]
        return self.palette[rnd.choice(pool)]

    # ------------------------------------------------------------ render
    def render(self, scale: float = 1.0) -> np.ndarray:
        """Render and return an (H*scale, W*scale, 4) RGBA uint8 array."""
        gw, gh = round(W * scale), round(H * scale)
        surface = skia.Surface(gw, gh)
        canvas = self.canvas = surface.getCanvas()

        paper = self._paper(gw, gh, scale)
        canvas.drawImage(skia.Image.fromarray(paper, colorType=skia.kRGBA_8888_ColorType), 0, 0)
        canvas.save()
        canvas.scale(scale, scale)

        self.rng = _stream(self.seed, 1)
        self._pastel_haze()
        self.rng = _stream(self.seed, 2)
        for r in range(self.rows):
            for c in range(self.cols):
                self._draw_cell(c, r)
        self.rng = _stream(self.seed, 3)
        self._shatter_nest()
        self.rng = _stream(self.seed, 4)
        self._mid_field_strokes()
        self.rng = _stream(self.seed, 5)
        self._hero_strokes()
        canvas.restore()

        img = surface.makeImageSnapshot().toarray(colorType=skia.kRGBA_8888_ColorType)
        self.canvas = None
        return self._grain(img)

    # ------------------------------------------------------------ cells
    def _draw_cell(self, c: int, r: int) -> None:
        P, rnd, B, CS, CELL = self.P, self.rng, self.bounds, self.cs, self.cell
        u, v = self.field_uv(c, r)
        gd = self.geom_disorder(u, v)
        core = self.chaos_core(u, v)

        base_cx = self.gx0 + c * self.pitch_x + CELL / 2
        base_cy = self.gy0 + r * self.pitch_y + CELL / 2
        max_shift = (2 + gd * 28 * P["drift"]) * CS
        cx = constrain(base_cx + rnd.uniform(-max_shift, max_shift), B["cell"][0], B["cell"][2])
        cy = constrain(base_cy + rnd.uniform(-max_shift, max_shift), B["cell"][1], B["cell"][3])

        prog = constrain(0.5 * u + 0.5 * v + 0.25 * u * v, 0, 1)
        cell_w = lerp(P["weightMin"], P["weightMax"], prog ** 0.88) * math.sqrt(CS)

        base_rings = int(P["rings"])
        rings = base_rings + 1 if (gd < 0.22 and ((c == 0 and r < 3) or rnd.random() < 0.36)) else base_rings
        inner = CELL * P["innerSize"] * (27 / 33 if rings > base_rings else 1)
        inset = (CELL - inner) / (2 * max(1, rings - 1))

        calm = u < 0.45 and v < 0.45 and gd < 0.36
        has_color, accent_ring, accent_col, double_inner = False, -1, None, False
        if calm and not (c == 0 and r == 0) and rnd.random() < P["calmAccent"]:
            has_color = True
            accent_col = self.palette[rnd.choice(TL_WARM_COLORS if (c <= 2 and r <= 2) else TL_ACCENT_COLORS)]
            accent_ring = 0 if rnd.random() < 0.44 else rings - 1
            if accent_ring == rings - 1 and rnd.random() < 0.45:
                double_inner = True

        forced = -1
        if not calm and core < 0.55:
            force_p = (0.52 if r <= 2 else 0.74) * min(P["colorAmount"], 1.3)
            if rnd.random() < force_p:
                forced = 0 if rnd.random() < 0.55 else int(rnd.uniform(1, rings))

        ca = P["colorAmount"]
        for i in range(rings):
            s = CELL - 2 * inset * i
            if s < 18 * min(1, CS):
                break
            ring_frac = i / (rings - 1) if rings > 1 else 0
            is_outer, is_inner = i == 0, i >= rings - 2

            col = self.ink
            if calm:
                if has_color and (i == accent_ring or (double_inner and i == rings - 2)):
                    col = accent_col
            elif core > 0.58:
                col = self.ink if rnd.random() < 0.05 else self.pick_color(u, v, cx, cy, False, True)
            else:
                upper_bias = -0.10 if r <= 3 else 0
                base_p = (0.11 + 0.30 * gd + 0.66 * core + upper_bias) * ca
                boost = 0.15 if is_outer else (0.10 if is_inner else -0.08)
                if i == forced or rnd.random() < constrain(base_p + boost * min(1, ca), 0.05 * min(1, ca), 0.94):
                    col = self.pick_color(u, v, cx, cy, False, core > 0.3)

            if core > 0.52 and rnd.random() < core * 0.88 * P["shatter"]:
                shards = 2 if rnd.random() < 0.45 else 3
                sx = constrain(cx + rnd.uniform(-46, 46) * CS, B["shard_c"][0], B["shard_c"][2])
                sy = constrain(cy + rnd.uniform(-46, 46) * CS, B["shard_c"][1], B["shard_c"][3])
                self._shard(sx, sy, s * rnd.uniform(0.45, 0.74), shards, cell_w * rnd.uniform(0.95, 1.25), col)
                continue

            reduced = max(3, int(P["sides"]) - 1)
            sides = reduced if (is_inner and gd > 0.28 and rnd.random() < (gd - 0.2) * 1.45 * P["triangles"]) else int(P["sides"])

            ring_shift = gd * (12 + 22 * ring_frac) * P["drift"] * CS
            rx = constrain(cx + rnd.uniform(-ring_shift, ring_shift), B["ring"][0], B["ring"][2])
            ry = constrain(cy + rnd.uniform(-ring_shift, ring_shift), B["ring"][1], B["ring"][3])
            rot_amp = 0.008 + gd ** 1.25 * (0.36 + 0.62 * ring_frac) * P["rotation"]
            rot = rnd.uniform(-rot_amp, rot_amp)
            jit = ((1.1 if gd < 0.14 else 1.7) + gd ** 1.12 * (20 + 18 * ring_frac)
                   + (2.0 if is_inner and gd > 0.14 else 0)) * P["cornerJitter"] * CS
            rad = (s / 2) * (1 + rnd.uniform(-0.08, 0.16) * gd)
            over = (rnd.uniform(-0.8, 2.5) if gd < 0.16 else rnd.uniform(2, 6 + gd * 19)) * P["overshoot"] * CS
            w = cell_w * (rnd.uniform(1.0, 1.16) if is_outer else rnd.uniform(0.88, 1.08))
            taper = constrain(0.16 + gd * 0.54, 0.16, 0.66)
            self._poly(rx, ry, rad, sides, rot, jit, over, w, col, taper)

        if gd > 0.38:
            n_extra = int((gd ** 1.65 * 3.0 + core ** 1.15 * 2.8 + rnd.random() * gd * 1.5) * P["extras"])
            for _ in range(n_extra):
                ex = constrain(cx + rnd.uniform(-52, 52) * gd * CS, B["extra"][0], B["extra"][2])
                ey = constrain(cy + rnd.uniform(-52, 52) * gd * CS, B["extra"][1], B["extra"][3])
                if core > 0.42:
                    col = self.ink if rnd.random() < 0.06 else self.pick_color(u, v, ex, ey, False, True)
                else:
                    col = self.pick_color(u, v, ex, ey, True, False)
                w = cell_w * rnd.uniform(0.95, 1.3)
                if core > 0.36 or rnd.random() < 0.48:
                    self._shard(ex, ey, rnd.uniform(44, 108) * CS, 3 if rnd.random() < 0.58 else 2, w, col)
                else:
                    self._poly(ex, ey, rnd.uniform(30, 68) * CS, 3 if rnd.random() < 0.55 else 4,
                               rnd.uniform(0, TWO_PI), (12 + gd * 24) * CS, (5 + gd * 16) * CS, w, col, 0.56)

    def _poly(self, cx, cy, rad, sides, rot, jit, over, w, col, taper) -> None:
        rnd, b = self.rng, self.bounds["poly"]
        if sides == 4:
            base, rr = -PI * 0.75, rad * math.sqrt(2)
        elif sides == 3:
            base, rr = -HALF_PI + rnd.uniform(-0.6, 0.6), rad * 1.18
        else:
            base, rr = -HALF_PI + rnd.uniform(-0.3, 0.3), rad / math.cos(PI / sides)
        pts = []
        for i in range(sides):
            a = base + rot + TWO_PI * i / sides
            pts.append((constrain(cx + math.cos(a) * rr + rnd.uniform(-jit, jit), b[0], b[2]),
                        constrain(cy + math.sin(a) * rr + rnd.uniform(-jit, jit), b[1], b[3])))
        for i in range(sides):
            x1, y1 = pts[i]
            x2, y2 = pts[(i + 1) % sides]
            ln = math.hypot(x2 - x1, y2 - y1) or 1
            ux, uy = (x2 - x1) / ln, (y2 - y1) / ln
            o1, o2 = over * rnd.uniform(0.3, 1.25), over * rnd.uniform(0.3, 1.25)
            self.marker(x1 - ux * o1, y1 - uy * o1, x2 + ux * o2, y2 + uy * o2,
                        col, w * rnd.uniform(0.92, 1.08), 0.96, taper)

    def _shard(self, cx, cy, rad, edges, w, col) -> None:
        rnd, bp, be = self.rng, self.bounds["shard_pt"], self.bounds["shard_end"]
        start = rnd.uniform(0, TWO_PI)
        pts = []
        for i in range(3):
            a = start + TWO_PI * i / 3 + rnd.uniform(-0.45, 0.45)
            rr = rad * rnd.uniform(0.65, 1.2)
            pts.append((constrain(cx + math.cos(a) * rr, bp[0], bp[2]), constrain(cy + math.sin(a) * rr, bp[1], bp[3])))
        k = max(1.0, self.cs)  # overshoot shrinks with small cells, never grows past reference
        for i in range(min(edges, 3)):
            x1, y1 = pts[i]
            x2, y2 = pts[(i + 1) % 3]
            ln = math.hypot(x2 - x1, y2 - y1) or 1
            ux, uy = (x2 - x1) / ln, (y2 - y1) / ln
            o1, o2 = rnd.uniform(10, 30) * min(k, self.cs), rnd.uniform(10, 30) * min(k, self.cs)
            self.marker(constrain(x1 - ux * o1, be[0], be[2]), constrain(y1 - uy * o1, be[1], be[3]),
                        constrain(x2 + ux * o2, be[0], be[2]), constrain(y2 + uy * o2, be[1], be[3]),
                        col, w * rnd.uniform(0.88, 1.15), 0.92, 0.62)

    # ------------------------------------------------------------ overlays
    def _overlay(self, x1, y1, x2, y2, col, w, alpha, taper) -> None:
        self.marker(self.mx(x1), self.my(y1), self.mx(x2), self.my(y2), col, w * self.L, alpha, taper)

    def _shatter_nest(self) -> None:
        rnd, pal = self.rng, self.palette
        for _ in range(int(self.P["nest"])):
            rx = lerp(900, 1615, rnd.random() ** 0.74)
            ry = lerp(940, 1625, rnd.random() ** 0.74)
            if (rx - 900) + (ry - 940) < 340 and rnd.random() < 0.76:
                continue
            col = self.ink if rnd.random() < 0.04 else pal[rnd.choice(NEST_COLORS)]
            a = rnd.uniform(0, TWO_PI)
            ln = rnd.uniform(95, 225)
            w = rnd.uniform(14, 22)
            x1 = constrain(rx - math.cos(a) * ln * 0.5, 780, 1648)
            y1 = constrain(ry - math.sin(a) * ln * 0.5, 800, 1665)
            x2 = constrain(rx + math.cos(a) * ln * 0.5, 780, 1648)
            y2 = constrain(ry + math.sin(a) * ln * 0.5, 800, 1665)
            self._overlay(x1, y1, x2, y2, col, w, 0.93, 0.62)
            if rnd.random() < 0.48:
                a2 = a + rnd.uniform(0.65, 1.5) * (1 if rnd.random() < 0.5 else -1)
                ln2 = ln * rnd.uniform(0.55, 0.92)
                mx_ = lerp(x1, x2, rnd.uniform(0.2, 0.8))
                my_ = lerp(y1, y2, rnd.uniform(0.2, 0.8))
                self._overlay(constrain(mx_ - math.cos(a2) * ln2 * 0.5, 780, 1648),
                              constrain(my_ - math.sin(a2) * ln2 * 0.5, 800, 1665),
                              constrain(mx_ + math.cos(a2) * ln2 * 0.5, 780, 1648),
                              constrain(my_ + math.sin(a2) * ln2 * 0.5, 800, 1665),
                              col, w * rnd.uniform(0.86, 1.05), 0.92, 0.62)

    def _mid_field_strokes(self) -> None:
        rnd = self.rng
        specs = [
            ((690, 760), (580, 665), (HALF_PI - 0.10, HALF_PI + 0.10), (220, 285), (18, 23), [7]),
            ((870, 960), (515, 585), (-0.52, -0.32), (270, 345), (18, 23), [3, 4]),
            ((645, 745), (735, 825), (0.72, 0.92), (330, 420), (18, 23), [9]),
            ((885, 985), (815, 915), (0.88, 1.12), (280, 370), (16, 21), [0, 1]),
        ]
        for cxr, cyr, angr, lenr, wr, cols in specs[: int(self.P["midStrokes"])]:
            cx, cy = rnd.uniform(*cxr), rnd.uniform(*cyr)
            a, ln = rnd.uniform(*angr), rnd.uniform(*lenr)
            col = self.palette[rnd.choice(cols)]
            self._overlay(cx - math.cos(a) * ln * 0.5, cy - math.sin(a) * ln * 0.5,
                          cx + math.cos(a) * ln * 0.5, cy + math.sin(a) * ln * 0.5,
                          col, rnd.uniform(*wr), 0.95, 0.54)

    def _hero_strokes(self) -> None:
        rnd, P = self.rng, self.P
        families = [
            (1, (1180, 1340), (1015, 1095), (-0.24, -0.05), (440, 560), (42, 52), [10]),
            (1, (1280, 1440), (985, 1065), (0.10, 0.34), (380, 480), (42, 52), [3]),
            (1, (1180, 1340), (1180, 1275), (-0.62, -0.34), (390, 500), (40, 50), [4]),
            (2, (1060, 1240), (1170, 1340), (0.58, 0.86), (520, 680), (36, 46), [2, 2]),
            (1, (1260, 1420), (1265, 1365), (-0.30, -0.08), (460, 590), (38, 48), [0, 1]),
            (1, (1340, 1490), (960, 1120), (-1.05, -0.78), (440, 560), (34, 44), [5, 1]),
            (1, (1340, 1480), (1410, 1520), (-1.06, -0.78), (500, 640), (36, 46), [0, 2]),
            (1, (920, 1060), (1455, 1555), (-1.10, -0.82), (460, 580), (34, 44), [6]),
            (2, (1040, 1210), (1430, 1530), (1.38, 1.66), (420, 540), (34, 44), [5, 0]),
        ]
        strokes = []
        for n, cxr, cyr, angr, lenr, wr, cols in families:
            for i in range(round(n * P["heroes"])):
                cx, cy = rnd.uniform(*cxr), rnd.uniform(*cyr)
                a, ln = rnd.uniform(*angr), rnd.uniform(*lenr)
                w = rnd.uniform(*wr) * P["heroWidth"]
                col = self.palette[cols[i % len(cols)]]
                strokes.append((constrain(cx - math.cos(a) * ln * 0.5, 740, 1645),
                                constrain(cy - math.sin(a) * ln * 0.5, 790, H + 30),
                                constrain(cx + math.cos(a) * ln * 0.5, 740, 1645),
                                constrain(cy + math.sin(a) * ln * 0.5, 790, H + 30), w, col))
        rnd.shuffle(strokes)
        for x1, y1, x2, y2, w, col in strokes:
            self._overlay(x1, y1, x2, y2, col, w, 0.90, 0.48)

    # ------------------------------------------------------------ marker
    def marker(self, x1, y1, x2, y2, col: Color, w: float, alpha: float = 1.0, taper_amt: float = 0.45) -> None:
        """Bristled felt-tip / paint-marker stroke."""
        P, rnd, noise, canvas = self.P, self.rng, self.noise, self.canvas
        base_alpha = alpha
        alpha *= P["opacity"]
        taper_amt = min(0.95, taper_amt * P["taper"])
        ln = math.hypot(x2 - x1, y2 - y1) or 1
        big, med = w > 24, w > 12
        is_ink = col == self.ink

        step = max(1.3, w * (0.19 if big else 0.22))
        bow = rnd.uniform(-1, 1) * min(18 if big else 6.5, ln * (0.032 if big else 0.024)) * P["wobble"]
        nz = rnd.uniform(0, 1000)
        asym = rnd.uniform(0.42, 0.58)

        # Shorten the stroke so its full painted extent stays inside the safe rect.
        m = w * 0.63 + abs(bow) + (5.2 if big else 2.8) * P["wobble"] * 0.5 + ((9.6 if big else 6.2) if P["specks"] > 0 else 0)
        S = self.safe
        r = (S[0] + m, S[1] + m, S[2] - m, S[3] - m)
        if r[0] >= r[2] or r[1] >= r[3]:
            return
        c = clip_seg(x1, y1, x2, y2, r)
        if c is None:
            return
        x1, y1, x2, y2 = c
        ln = math.hypot(x2 - x1, y2 - y1)
        if ln < w * 0.6:
            return
        nx, ny = -(y2 - y1) / ln, (x2 - x1) / ln
        n = max(2, math.ceil(ln / step))

        wob_amp = (5.2 if big else (2.8 if med else 2.3)) * P["wobble"]
        tpow = 0.46 if big else 0.34
        apow = asym / 0.5
        pts = []
        for i in range(n + 1):
            t = i / n
            wob = math.sin(t * PI) * bow + (noise(nz + t * ln * 0.018) - 0.5) * wob_amp
            s_curve = math.sin(t ** apow * PI)
            taper = (1 - taper_amt) + taper_amt * max(0.001, s_curve) ** tpow
            swell = (0.74 + 0.52 * noise(nz + 50 + t * ln * 0.014)) if big else (0.82 + 0.36 * noise(nz + 50 + t * ln * 0.038))
            pts.append((lerp(x1, x2, t) + nx * wob, lerp(y1, y2, t) + ny * wob, w * 0.5 * taper * swell))

        paint, sp = self.paint, self.stroke_paint
        ink = self.ink

        # 1. overlapping circular body dabs
        dab_a = min(1.0, (0.36 if big else (0.48 if med else 0.54)) * alpha)
        for i, (x, y, rr) in enumerate(pts):
            if is_ink:
                tint = noise(nz + i * 0.35)
                if tint < 0.33:
                    cr, cg, cb = ink[0] - 6 + rnd.uniform(-5, 8), ink[1] + 8 + rnd.uniform(-6, 10), ink[2] - 6 + rnd.uniform(-5, 8)
                elif tint < 0.66:
                    cr, cg, cb = ink[0] - 4 + rnd.uniform(-5, 8), ink[1] - 4 + rnd.uniform(-5, 8), ink[2] + 12 + rnd.uniform(-6, 10)
                else:
                    cr, cg, cb = ink[0] + 10 + rnd.uniform(-6, 10), ink[1] - 6 + rnd.uniform(-5, 8), ink[2] + 4 + rnd.uniform(-6, 10)
            else:
                h = rnd.uniform(-10, 10)
                cr = col[0] + h + rnd.uniform(-5, 5)
                cg = col[1] + h * 0.65 + rnd.uniform(-5, 5)
                cb = col[2] + rnd.uniform(-7, 9)
            paint.setColor(_argb(cr, cg, cb, dab_a))
            canvas.drawCircle(x, y, rr, paint)

        # 2. longitudinal bristle ribs
        lanes = 5 if big else (3 if med else 2)
        bg = P["bristle"]
        for lane_i in range(lanes):
            lane = 0 if lanes == 1 else (lane_i / (lanes - 1) - 0.5) * (1.28 if big else 0.92)
            light = lane_i % 2 == 1
            if big or med:
                if light:
                    bst = 26 if is_ink else 44
                    sp.setColor(_argb(col[0] + bst, col[1] + bst, col[2] + bst, (0.16 if big else 0.12) * alpha * bg))
                else:
                    dim = 0.62 if is_ink else 0.72
                    sp.setColor(_argb(col[0] * dim, col[1] * dim, col[2] * dim, (0.22 if big else 0.16) * alpha * bg))
                sp.setStrokeWidth(max(1.0, w * (0.085 if big else 0.11)))
                if len(pts) > 3:
                    path = skia.Path()
                    x, y, rr = pts[1]
                    path.moveTo(x + nx * lane * rr, y + ny * lane * rr)
                    for x, y, rr in pts[2:-1]:
                        path.lineTo(x + nx * lane * rr, y + ny * lane * rr)
                    canvas.drawPath(path, sp)
            if light:
                bst = 32 if is_ink else 50
                paint.setColor(_argb(col[0] + bst, col[1] + bst, col[2] + bst, (0.16 if big else 0.15) * alpha * bg))
            else:
                dim = 0.65 if is_ink else 0.70
                paint.setColor(_argb(col[0] * dim, col[1] * dim, col[2] * dim, (0.19 if big else 0.18) * alpha * bg))
            for i in range(1, len(pts) - 1, 1 if big else 2):
                if rnd.random() < 0.28:
                    continue
                x, y, rr = pts[i]
                off = (lane + rnd.uniform(-0.1, 0.1)) * rr
                bx = x + nx * off + rnd.uniform(-1.2, 1.2)
                by = y + ny * off + rnd.uniform(-1.2, 1.2)
                br = max(0.8, rr * (rnd.uniform(0.11, 0.22) if big else rnd.uniform(0.14, 0.24)))
                canvas.drawCircle(bx, by, br, paint)

        # 3. splatter specks hugging the stroke edge
        n_specks = int(ln * (0.03 if big else 0.055) * P["specks"] * base_alpha)
        for _ in range(n_specks):
            x, y, rr = pts[int(rnd.random() * len(pts))]
            side = -1 if rnd.random() < 0.5 else 1
            off = rr + rnd.uniform(0.8, 7.5 if big else 4.6)
            sr = rnd.uniform(0.7, 2.1 if big else 1.6)
            if is_ink:
                paint.setColor(_argb(92, 94, 90, rnd.uniform(0.14, 0.30)))
            else:
                paint.setColor(_argb(col[0] * 0.72 + 48, col[1] * 0.72 + 48, col[2] * 0.72 + 48, rnd.uniform(0.14, 0.28)))
            canvas.drawCircle(x + nx * side * off, y + ny * side * off, sr, paint)

    # ------------------------------------------------------------ surface
    def _pastel_haze(self) -> None:
        """Translucent pastel facets on their own layer, feathered out before the border."""
        P, rnd, canvas, L = self.P, self.rng, self.canvas, self.L
        canvas.saveLayer()
        paint = self.paint
        for _ in range(round(82 * P["haze"])):
            right = rnd.random() < 0.48
            cx = self.mx(rnd.uniform(1340, W + 150) if right else rnd.uniform(760, W + 130))
            cy = self.my(rnd.uniform(500, H + 120) if right else rnd.uniform(1200, H + 150))
            c = rnd.choice(HAZE_COLS)
            rad = rnd.uniform(140, 360) * L
            a0 = rnd.uniform(0, TWO_PI)
            paint.setColor(_argb(*c, rnd.uniform(0.032, 0.068)))
            path = skia.Path()
            for k in range(3):
                a = a0 + TWO_PI * k / 3 + rnd.uniform(-0.4, 0.4)
                rr = rad * rnd.uniform(0.6, 1.2)
                (path.lineTo if k else path.moveTo)(cx + math.cos(a) * rr, cy + math.sin(a) * rr)
            path.close()
            canvas.drawPath(path, paint)
        for _ in range(round(34 * P["haze"])):
            cx = self.mx(rnd.uniform(1160, W + 90))
            cy = self.my(rnd.uniform(940, H + 90))
            c = rnd.choice(HAZE_COLS)
            paint.setColor(_argb(*c, rnd.uniform(0.028, 0.055)))
            canvas.drawCircle(cx, cy, rnd.uniform(55, 175) * L, paint)

        # Feathered mask: erase everything outside the (blurred) safe rect.
        S, f = self.safe, 70
        hole = skia.Path()
        hole.setFillType(skia.PathFillType.kEvenOdd)
        hole.addRect(skia.Rect.MakeLTRB(-W, -H, 2 * W, 2 * H))
        hole.addRect(skia.Rect.MakeLTRB(S[0] + f, S[1] + f, S[2] - f, S[3] - f))
        mask = skia.Paint(AntiAlias=True, Color=skia.ColorBLACK, BlendMode=skia.BlendMode.kDstOut,
                          MaskFilter=skia.MaskFilter.MakeBlur(skia.kNormal_BlurStyle, f / 2))
        canvas.drawPath(hole, mask)
        canvas.restore()

    def _paper(self, gw: int, gh: int, scale: float) -> np.ndarray:
        rng = np.random.default_rng([self.seed, 6])
        ys = np.arange(0, gh, 2, dtype=float)[:, None]
        xs = np.arange(0, gw, 2, dtype=float)[None, :]
        mottle = (self.noise.grid(xs / scale * 0.0025, ys / scale * 0.0025) - 0.5) * 11 * self.P["mottle"]
        tone = (ys / gh - xs / gw) * 3.5
        delta = np.stack([mottle + tone, mottle + tone * 0.7, mottle - 1.2 + tone * 0.5], axis=-1)
        delta = delta.repeat(2, axis=0).repeat(2, axis=1)[:gh, :gw]
        fine = rng.uniform(-2.0, 2.0, size=(gh, gw, 1))
        rgb = np.clip(np.asarray(self.paper, float) + delta + fine, 0, 255)
        out = np.empty((gh, gw, 4), np.uint8)
        out[..., :3] = rgb.astype(np.uint8)
        out[..., 3] = 255
        return out

    def _grain(self, img: np.ndarray) -> np.ndarray:
        a = 4.0 * self.P["grain"]
        if a == 0:
            return img
        rng = np.random.default_rng([self.seed, 7])
        n = rng.uniform(-a, a, size=img.shape[:2] + (1,))
        img[..., :3] = np.clip(img[..., :3].astype(float) + n, 0, 255).astype(np.uint8)
        return img


def _argb(r: float, g: float, b: float, a: float) -> int:
    r = 0 if r < 0 else 255 if r > 255 else int(r)
    g = 0 if g < 0 else 255 if g > 255 else int(g)
    b = 0 if b < 0 else 255 if b > 255 else int(b)
    a = 0 if a < 0 else 255 if a >= 1 else int(a * 255 + 0.5)
    return (a << 24) | (r << 16) | (g << 8) | b


def render(params: dict[str, Any] | None = None, seed: int = 42, scale: float = 1.0) -> np.ndarray:
    """Render one image; returns an RGBA uint8 array of shape (H*scale, W*scale, 4)."""
    return Renderer(params, seed).render(scale)


def encode_png(img: np.ndarray) -> bytes:
    """Encode an RGBA uint8 array as PNG bytes."""
    image = skia.Image.fromarray(np.ascontiguousarray(img), colorType=skia.kRGBA_8888_ColorType)
    data = image.encodeToData(skia.kPNG, 100)
    if data is None:
        raise OSError("failed to encode PNG")
    return bytes(data)


def save_png(img: np.ndarray, path: str | Path) -> Path:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(encode_png(img))
    return path
