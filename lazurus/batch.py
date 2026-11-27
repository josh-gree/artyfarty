"""Render many universe samples as small thumbnails, resumably, in parallel.

Layout of the output directory::

    thumbs/000001.png ...      one PNG per sample
    samples.jsonl              {"id", "seed", "mutate", "params"} per line, sorted by id
"""

from __future__ import annotations

import json
import time
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path

from .params import sample_universe
from .render import render, save_png


def sample_seed(n: int) -> int:
    return 1000 + n * 37


def thumb_path(out: Path, n: int) -> Path:
    return out / "thumbs" / f"{n:06d}.png"


def _render_one(job: tuple[int, float, float, str]) -> dict:
    n, mutate, scale, out = job
    params = sample_universe(n, mutate)
    seed = sample_seed(n)
    save_png(render(params, seed, scale), thumb_path(Path(out), n))
    return {"id": n, "seed": seed, "mutate": mutate, "params": params}


def batch(out: str | Path, n: int, start: int = 1, mutate: float = 0.55, scale: float = 0.1,
          workers: int | None = None) -> Path:
    out = Path(out)
    (out / "thumbs").mkdir(parents=True, exist_ok=True)
    index_path = out / "samples.jsonl"

    records: dict[int, dict] = {}
    if index_path.exists():
        for line in index_path.read_text().splitlines():
            if line.strip():
                r = json.loads(line)
                records[r["id"]] = r

    ids = range(start, start + n)
    todo = [i for i in ids if i not in records or not thumb_path(out, i).exists()]
    print(f"{len(ids) - len(todo)} already rendered, {len(todo)} to go", flush=True)

    t0 = time.perf_counter()
    done = 0
    with ProcessPoolExecutor(max_workers=workers) as pool, index_path.open("a") as f:
        futures = [pool.submit(_render_one, (i, mutate, scale, str(out))) for i in todo]
        for fut in as_completed(futures):
            r = fut.result()
            records[r["id"]] = r
            f.write(json.dumps(r) + "\n")
            done += 1
            if done % 100 == 0 or done == len(todo):
                f.flush()
                rate = done / (time.perf_counter() - t0)
                eta = (len(todo) - done) / rate if rate else 0
                print(f"{done}/{len(todo)}  {rate:.1f}/s  eta {eta / 60:.1f} min", flush=True)

    # Rewrite the index sorted and de-duplicated.
    with index_path.open("w") as f:
        for i in sorted(records):
            f.write(json.dumps(records[i]) + "\n")
    return index_path
