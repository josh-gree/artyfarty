# lazurus

A pure-Python generator for the lazurus marker-grid images: a Schotter-inspired grid of hand-drawn concentric polygons that thickens, distorts, picks up colour and shatters into a polychrome nest. It's a Python port of the `sketch.js` p5 sketch. Drawing uses skia-python and the Perlin noise comes from the `noise` package.

## Setup

Gists are flat, so put the `.py` files in a `lazurus/` package directory first:

```sh
mkdir lazurus && mv *.py lazurus/
pip install skia-python noise numpy      # Python >= 3.13
python -m lazurus.cli render                         # defaults, seed 42 -> lazurus-42.png
python -m lazurus.cli render --seed 7 -o out.png
python -m lazurus.cli render -u 12 --json            # params from universe sample 12 (+ sidecar JSON)
python -m lazurus.cli render -p '{"cols":14,"palette":"riso"}' --scale 2
python -m lazurus.cli sweep -k cols,rings            # one contact sheet per parameter
python -m lazurus.cli batch -n 500                   # many universe thumbnails (resumable)
```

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
