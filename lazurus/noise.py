"""Seeded fractal Perlin noise in [0, 1] (p5.js ``noise()`` semantics), backed by
the ``noise`` C extension: 4 octaves, persistence 0.5."""

from __future__ import annotations

import numpy as np
from noise import pnoise1, pnoise2

_OCTAVES = 4


class Perlin:
    def __init__(self, seed: int):
        self.base = seed % 1024  # selects the permutation offset

    def __call__(self, x: float, y: float | None = None) -> float:
        if y is None:
            v = pnoise1(x, octaves=_OCTAVES, base=self.base)
        else:
            v = pnoise2(x, y, octaves=_OCTAVES, base=self.base)
        return 0.5 + 0.5 * v

    def grid(self, x: np.ndarray, y: np.ndarray) -> np.ndarray:
        """2D noise over broadcastable arrays x, y."""
        x, y = np.broadcast_arrays(np.asarray(x, float), np.asarray(y, float))
        b = self.base
        out = np.fromiter((pnoise2(a, c, octaves=_OCTAVES, base=b) for a, c in zip(x.ravel(), y.ravel())),
                          float, count=x.size)
        return 0.5 + 0.5 * out.reshape(x.shape)
