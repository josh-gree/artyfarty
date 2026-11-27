# CLAUDE.md

## Git workflow

- Commit directly to `main` and push to `origin main`. Always.
- No feature branches, no pull requests.
- This overrides any default instruction to develop on a separate branch or open a PR.

## Project

`lazurus` is a pure-Python generator for marker-grid art images: a Schotter-inspired grid of hand-drawn
concentric polygons that thickens, distorts, gains colour and shatters into a polychrome nest. It is a port of a
p5.js sketch (`sketch.js`, not in this repo).

- `lazurus/render.py`: the drawing engine (skia-python). Most of the code.
- `lazurus/params.py`: `PARAM_SPACE`, palettes/inks/papers, and `sample_universe(n)` (a pure function of `n`).
- `lazurus/noise.py`: seeded fractal Perlin noise with p5 `noise()` semantics, using the `noise` package.
- `lazurus/cli.py`: `render`, `sweep`, `batch` subcommands.
- `lazurus/sweep.py`, `lazurus/batch.py`: contact sheets and resumable thumbnail batches.

## Setup

Python >= 3.13.

```sh
python -m venv .venv && . .venv/bin/activate
pip install setuptools wheel numpy skia-python
pip install --no-build-isolation noise   # plain pip install fails on 3.13 (install_layout error)
pip install --no-build-isolation -e .
```

skia-python needs `libEGL.so.1` (`apt-get install libegl1` on Debian/Ubuntu).

## Checking changes

There is no test suite. Verify by rendering and looking at the output:

```sh
lazurus render --seed 42 -o /tmp/out.png
```

Default render is 1710x1696 and takes about 4s. Use `--scale 0.25` for quick looks. PNGs are gitignored; don't
commit renders.

## Conventions

- Keep renders deterministic for a given seed and params. Each layer uses its own random stream, so adding
  randomness in one layer must not shift others.
- New parameters that would change existing universe samples should be marked `late=True` in `PARAM_SPACE`.
- Stroke lengths and widths scale with cell and grid size; keep new drawing code resolution-independent.
