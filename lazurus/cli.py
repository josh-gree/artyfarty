"""Command line: ``lazurus render``, ``show``, ``params``, ``sweep``, ``batch``."""

from __future__ import annotations

import argparse
import base64
import json
import random
import shutil
import sys
import time
from pathlib import Path

from .params import DEFAULT_PARAMS, PARAM_SPACE, resolve_params, sample_universe
from .render import encode_png, render, save_png


_SPACE = {p.key: p for p in PARAM_SPACE}


def _parse_sets(pairs: list[str]) -> dict:
    """Turn ``["cols=14", "palette=riso"]`` into typed overrides, checked against PARAM_SPACE."""
    out = {}
    for pair in pairs:
        key, sep, raw = pair.partition("=")
        if not sep:
            raise ValueError(f"expected key=value, got {pair!r}")
        p = _SPACE.get(key)
        if p is None:
            raise ValueError(f"unknown parameter {key!r} (see `lazurus params`)")
        if p.kind == "enum":
            if raw not in p.options:
                raise ValueError(f"{key} must be one of: {', '.join(p.options)}")
            out[key] = raw
        else:
            out[key] = int(raw) if p.kind == "int" else float(raw)
            lo, hi = p.range
            if not lo <= out[key] <= hi:
                print(f"warning: {key}={raw} is outside its usual range {lo} .. {hi}", file=sys.stderr)
    return out


def _base_params(args: argparse.Namespace, universe: int | None) -> dict:
    params = sample_universe(universe, args.mutate) if universe is not None else {}
    if args.params:
        params.update(json.loads(args.params))
    params.update(_parse_sets(args.set))
    return resolve_params(params)


def _cmd_params(args: argparse.Namespace) -> int:
    group = None
    for p in PARAM_SPACE:
        if p.group != group:
            group = p.group
            print(f"\n{group}")
        values = " | ".join(p.options) if p.kind == "enum" else f"{p.range[0]} .. {p.range[1]}"
        default = DEFAULT_PARAMS[p.key]
        default = round(default, 3) if isinstance(default, float) else default
        print(f"  {p.key:<13}{values:<52}default {default:<8} {p.desc}")
    return 0


def _cmd_render(args: argparse.Namespace) -> int:
    params = _base_params(args, args.universe)
    seed = args.seed
    if seed is None:
        seed = 1000 + args.universe * 37 if args.universe is not None else 42

    out = Path(args.out or (f"sample-{args.universe:03d}.png" if args.universe is not None else f"lazurus-{seed}.png"))
    t0 = time.perf_counter()
    img = render(params, seed, args.scale)
    save_png(img, out)
    if args.json:
        out.with_suffix(".json").write_text(json.dumps(
            {"seed": seed, "universe": args.universe, "scale": args.scale, "params": params}, indent=2))
    print(f"wrote {out} ({img.shape[1]}x{img.shape[0]}) in {time.perf_counter() - t0:.1f}s")
    return 0


def _cmd_sweep(args: argparse.Namespace) -> int:
    from .sweep import sweep

    t0 = time.perf_counter()
    keys = [k.strip() for k in args.keys.split(",")] if args.keys else None
    paths = sweep(args.out, keys, args.n, args.seed, args.scale, args.cols, args.workers)
    print(f"wrote {len(paths)} sweep sheets to {args.out} in {time.perf_counter() - t0:.1f}s")
    return 0


def _cmd_batch(args: argparse.Namespace) -> int:
    from .batch import batch

    t0 = time.perf_counter()
    path = batch(args.out, args.n, args.start, args.mutate, args.scale, args.workers)
    print(f"wrote {path} in {(time.perf_counter() - t0) / 60:.1f} min")
    return 0


def _kitty_image(png: bytes, cols: int) -> str:
    """Escape sequence that draws a PNG inline with the kitty graphics protocol, `cols` cells wide."""
    data = base64.standard_b64encode(png)
    chunks = [data[i:i + 4096] for i in range(0, len(data), 4096)]
    out = []
    for i, chunk in enumerate(chunks):
        more = int(i < len(chunks) - 1)
        head = f"a=T,f=100,q=2,c={cols},m={more}" if i == 0 else f"m={more}"
        out.append(f"\033_G{head};{chunk.decode()}\033\\")
    return "".join(out)


def _cmd_show(args: argparse.Namespace) -> int:
    for _ in range(args.n):
        u = None if args.defaults else (args.universe if args.universe is not None else random.randint(1, 9999))
        seed = args.seed if args.seed is not None else random.randint(0, 999_999)
        params = _base_params(args, u)
        img = render(params, seed, args.scale)
        term = shutil.get_terminal_size()
        # Cells are roughly twice as tall as wide; keep the (near-square) image within the window height.
        cols = args.cols or max(10, min(term.columns, (term.lines - 2) * 2))
        sys.stdout.write(_kitty_image(encode_png(img), cols) + "\n")
        cmd = ["lazurus render", f"--seed {seed}"] + ([f"-u {u}"] if u is not None else [])
        if args.params:
            cmd.append(f"-p '{args.params}'")
        print(" ".join(cmd + args.set))
        sys.stdout.flush()
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="lazurus", description="Generate lazurus marker-grid images.")
    sub = ap.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("render", help="render a single sample to a PNG")
    r.add_argument("--seed", type=int, help="random seed (default 42, or 1000+37*u with --universe)")
    r.add_argument("-u", "--universe", type=int, help="draw params from universe sample N")
    r.add_argument("--mutate", type=float, default=0.55, help="universe distance from defaults (default 0.55)")
    r.add_argument("-p", "--params", help='JSON param overrides, e.g. \'{"cols": 14, "palette": "riso"}\'')
    r.add_argument("set", nargs="*", metavar="key=value", help="param overrides, e.g. cols=14 palette=riso")
    r.add_argument("--scale", type=float, default=1.0, help="render scale; 1 = 1710x1696")
    r.add_argument("-o", "--out", help="output PNG path")
    r.add_argument("--json", action="store_true", help="also write a sidecar JSON with seed and params")
    r.set_defaults(func=_cmd_render)

    sh = sub.add_parser("show", help="render a random sample straight into a kitty terminal (no file written)")
    sh.add_argument("-n", type=int, default=1, help="how many images (default 1)")
    sh.add_argument("-u", "--universe", type=int, help="universe sample (default: random)")
    sh.add_argument("--seed", type=int, help="random seed (default: random)")
    sh.add_argument("--mutate", type=float, default=0.55, help="universe distance from defaults (default 0.55)")
    sh.add_argument("--scale", type=float, default=0.5, help="render scale (default 0.5)")
    sh.add_argument("--cols", type=int, help="display width in terminal cells (default: fit window)")
    sh.add_argument("-p", "--params", help="JSON param overrides")
    sh.add_argument("--defaults", action="store_true", help="start from default params instead of a random universe")
    sh.add_argument("set", nargs="*", metavar="key=value", help="param overrides, e.g. cols=14 palette=riso")
    sh.set_defaults(func=_cmd_show)

    pp = sub.add_parser("params", help="list every parameter with its range, options and default")
    pp.set_defaults(func=_cmd_params)

    s = sub.add_parser("sweep", help="vary each parameter alone across its range; one contact sheet per parameter")
    s.add_argument("-o", "--out", default="sweeps", help="output directory (default: sweeps)")
    s.add_argument("-k", "--keys", help="comma-separated parameter keys (default: all)")
    s.add_argument("-n", type=int, default=20, help="samples per numeric parameter (default 20)")
    s.add_argument("--seed", type=int, default=42)
    s.add_argument("--scale", type=float, default=0.25, help="tile render scale (default 0.25)")
    s.add_argument("--cols", type=int, default=5, help="tiles per row (default 5)")
    s.add_argument("--workers", type=int, help="parallel render processes (default: CPU count)")
    s.set_defaults(func=_cmd_sweep)

    b = sub.add_parser("batch", help="render many universe samples as thumbnails (resumable)")
    b.add_argument("-o", "--out", default="renders/universe", help="output directory (default: renders/universe)")
    b.add_argument("-n", type=int, default=10000, help="number of samples (default 10000)")
    b.add_argument("--start", type=int, default=1, help="first sample id (default 1)")
    b.add_argument("--mutate", type=float, default=0.55, help="universe distance from defaults (default 0.55)")
    b.add_argument("--scale", type=float, default=0.1, help="thumbnail scale (default 0.1 = 171x170)")
    b.add_argument("--workers", type=int, help="parallel render processes (default: CPU count)")
    b.set_defaults(func=_cmd_batch)


    args = ap.parse_args(argv)
    try:
        return args.func(args)
    except (ValueError, json.JSONDecodeError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
