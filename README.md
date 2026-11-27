# lazurus

A pure-Python generator for the lazurus marker-grid images: a Schotter-inspired grid of hand-drawn concentric polygons that thickens, distorts, picks up colour and shatters into a polychrome nest. It's a Python port of the `sketch.js` p5 sketch. Drawing uses skia-python and the Perlin noise comes from the `noise` package.

## Setup

```sh
python -m venv .venv && . .venv/bin/activate     # Python >= 3.13
pip install setuptools wheel numpy skia-python
pip install --no-build-isolation noise           # see note below
pip install --no-build-isolation -e .
```

Install notes:

- `noise` ships only an sdist whose `setup.py` breaks under pip's isolated build on Python 3.13
  (`AttributeError: install_layout`). Installing it with `--no-build-isolation`, after `setuptools` is
  already in the environment, works.
- skia-python needs the system EGL library (`libEGL.so.1`). On Debian/Ubuntu: `apt-get install libegl1`.

Usage:

```sh
lazurus render                                   # defaults, seed 42 -> lazurus-42.png
lazurus render --seed 7 -o out.png
lazurus render -u 12 --json                      # params from universe sample 12 (+ sidecar JSON)
lazurus render -p '{"cols":14,"palette":"riso"}' --scale 2
lazurus sweep -k cols,rings                      # one contact sheet per parameter
lazurus batch -n 500                             # many universe thumbnails (resumable)
```

`python -m lazurus.cli ...` works too, without installing the package.

From Python:

```python
from lazurus import render, save_png, sample_universe
save_png(render(sample_universe(3), seed=1111, scale=1.0), "out.png")
```

The parameters are in `PARAM_SPACE` in `params.py`. They match the JS sketch, except that the legacy `frame` option is gone. Other changes from the JS version:

- Each layer draws from its own random stream.
- The overlay strokes are mapped onto the current grid footprint.
- Stroke lengths and widths scale with cell and grid size.
- Universe sample numbers don't match the JS gallery.
