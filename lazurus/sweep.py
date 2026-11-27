"""One-at-a-time parameter sweeps: each parameter varied across its range with
everything else at the defaults, tiled into a single contact sheet."""

from __future__ import annotations

import math
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from typing import Any

import numpy as np
import skia

from .params import DEFAULT_PARAMS, PARAM_SPACE, Param
from .render import render, save_png

LABEL_H = 34


def sweep_values(d: Param, n: int = 20) -> list[Any]:
    if d.kind == "enum":
        return list(d.options)
    lo, hi = d.range
    if d.kind == "int":
        vals = sorted({int(round(v)) for v in np.linspace(lo, hi, n)})
        return vals
    return [round(float(v), 4) for v in np.linspace(lo, hi, n)]


def _render_tile(job: tuple[str, Any, int, float]) -> np.ndarray:
    key, value, seed, scale = job
    return render({key: value}, seed, scale)


def _label(tile: np.ndarray, text: str, highlight: bool) -> np.ndarray:
    h, w = tile.shape[:2]
    surface = skia.Surface(w, h + LABEL_H)
    c = surface.getCanvas()
    c.clear(skia.ColorWHITE)
    c.drawImage(skia.Image.fromarray(np.ascontiguousarray(tile), colorType=skia.kRGBA_8888_ColorType), 0, LABEL_H)
    font = skia.Font(skia.Typeface("Menlo"), 20)
    c.drawString(text, 8, 24, font, skia.Paint(AntiAlias=True, Color=skia.ColorBLACK))
    if highlight:
        c.drawRect(skia.Rect.MakeXYWH(2, 2, w - 4, h + LABEL_H - 4),
                   skia.Paint(AntiAlias=True, Style=skia.Paint.kStroke_Style, StrokeWidth=4,
                              Color=skia.Color(220, 40, 40)))
    return surface.makeImageSnapshot().toarray(colorType=skia.kRGBA_8888_ColorType)


def _fmt(v: Any) -> str:
    return f"{v:g}" if isinstance(v, float) else str(v)


def sweep(out_dir: str | Path, keys: list[str] | None = None, n: int = 20, seed: int = 42,
          scale: float = 0.25, cols: int = 5, workers: int | None = None) -> list[Path]:
    out_dir = Path(out_dir)
    params = [d for d in PARAM_SPACE if keys is None or d.key in keys]
    if keys:
        missing = set(keys) - {d.key for d in params}
        if missing:
            raise ValueError(f"unknown parameter(s): {', '.join(sorted(missing))}")

    jobs, index = [], []
    for d in params:
        for v in sweep_values(d, n):
            jobs.append((d.key, v, seed, scale))
            index.append((d, v))

    written = []
    with ProcessPoolExecutor(max_workers=workers) as pool:
        tiles = iter(pool.map(_render_tile, jobs, chunksize=2))
        for d in params:
            vals = sweep_values(d, n)
            default = DEFAULT_PARAMS[d.key]
            if d.kind == "enum":
                best = vals.index(default)
            else:
                best = min(range(len(vals)), key=lambda i: abs(vals[i] - default))
            labelled = [_label(next(tiles), f"{d.key} = {_fmt(v)}", i == best) for i, v in enumerate(vals)]
            th, tw = labelled[0].shape[:2]
            ncols = min(cols, len(labelled))
            nrows = math.ceil(len(labelled) / ncols)
            gap = 8
            sheet = np.full((nrows * th + (nrows - 1) * gap, ncols * tw + (ncols - 1) * gap, 4), 255, np.uint8)
            for i, t in enumerate(labelled):
                r, c = divmod(i, ncols)
                y, x = r * (th + gap), c * (tw + gap)
                sheet[y:y + th, x:x + tw] = t
            path = save_png(sheet, out_dir / f"sweep-{d.group.lower()}-{d.key}.png")
            written.append(path)
            print(f"{path}  ({len(vals)} values)", flush=True)
    return written
