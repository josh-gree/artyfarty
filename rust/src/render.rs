//! The renderer (port of `lazurus/render.py`): a Schotter-inspired grid of concentric hand-drawn polygons
//! that thickens, distorts, gains colour and shatters into a polychrome nest, overlaid with sweeping
//! bristled marker strokes.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use tiny_skia::{Pixmap, PixmapPaint, Transform};

use crate::canvas::{rgba, Canvas};
use crate::noise::Noise;
use crate::params::{Color, Field, Params};
use crate::rng::{self, IndexedRandom, Rng, RngExt, SliceRandom};

/// Full-size image width and height in px. `scale` multiplies these.
pub const W: f64 = 1710.0;
pub const H: f64 = 1696.0;

/// The cell size, in px, that every length in the drawing code was authored for.
const REF_CELL: f64 = 141.0;

// The overlays (nest, mid-field strokes, hero strokes, haze) were placed by hand in a reference frame: the
// original sketch's grid, whose top-left corner is (LEG_X0, LEG_Y0) and whose side is LEG_SPAN px. The
// chaos nest was centred on (ANCHOR, ANCHOR). AX, AY are that centre as a fraction of the grid.
const LEG_X0: f64 = 44.0;
const LEG_Y0: f64 = 39.0;
const LEG_SPAN: f64 = 1545.0;
const ANCHOR: f64 = 1290.0;
const AX: f64 = (ANCHOR - LEG_X0) / LEG_SPAN;
const AY: f64 = (ANCHOR - LEG_Y0) / LEG_SPAN;

// Colour pools: indices into the 11-slot palette (0 red, 1 vermilion, 2 maroon, 3 deep blue, 4 light blue,
// 5 orange, 6 yellow, 7 green, 8 teal, 9 pink, 10 purple). Repeats make a colour more likely.
/// Coloured rings away from the chaos core.
const EDGE_COLORS: &[usize] = &[0, 0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 9, 10, 10];
/// The chaos core and the shatter nest: richer in oranges, yellows, greens and pinks.
const NEST_COLORS: &[usize] = &[0, 0, 1, 1, 2, 3, 4, 4, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8, 8, 9, 9, 9, 10, 10];
/// Accent rings in the top-left (calmest) corner cells: warm reds.
const TL_WARM_COLORS: &[usize] = &[0, 0, 0, 1];
/// Accent rings in other calm cells, and colours on the calm side generally: mostly reds.
const TL_ACCENT_COLORS: &[usize] = &[0, 0, 0, 0, 1, 1, 2, 3, 6, 8];

/// The haze's pastel tints (fixed; not taken from the palette).
const HAZE_COLORS: &[Color] = &[[122, 162, 202], [148, 170, 200], [170, 146, 192], [216, 174, 144],
    [140, 182, 176], [206, 158, 172], [182, 188, 174]];

/// How far inside the safe rectangle the haze starts to fade, and the width (Gaussian sigma = FEATHER / 2)
/// of the fade, in full-size px.
const FEATHER: f64 = 70.0;

/// A family of overlay strokes, in reference-frame coordinates: each stroke is centred somewhere in the
/// `cx` × `cy` box, at an angle in `angle` (radians), with a length and width drawn from their ranges.
struct StrokeFamily {
    /// How many strokes at `heroes = 1` (hero strokes only).
    count: u32,
    cx: (f64, f64),
    cy: (f64, f64),
    angle: (f64, f64),
    length: (f64, f64),
    width: (f64, f64),
    /// Palette slots: picked at random (mid strokes) or cycled through (hero strokes).
    colors: &'static [usize],
}

impl StrokeFamily {
    fn centre(&self, rng: &mut Rng) -> (f64, f64) {
        (uniform(rng, self.cx), uniform(rng, self.cy))
    }
}

/// A random value in the range (lo, hi). Python: `rnd.uniform(*range)`.
fn uniform(rng: &mut Rng, (lo, hi): (f64, f64)) -> f64 {
    rng.random_range(lo..=hi)
}

const fn family(count: u32, cx: (f64, f64), cy: (f64, f64), angle: (f64, f64), length: (f64, f64), width: (f64, f64), colors: &'static [usize]) -> StrokeFamily {
    StrokeFamily { count, cx, cy, angle, length, width, colors }
}

/// The four mid-field strokes, in order: green (steep), blue, pink, red.
const MID_STROKES: [StrokeFamily; 4] = [
    family(1, (690.0, 760.0), (580.0, 665.0), (FRAC_PI_2 - 0.10, FRAC_PI_2 + 0.10), (220.0, 285.0), (18.0, 23.0), &[7]),
    family(1, (870.0, 960.0), (515.0, 585.0), (-0.52, -0.32), (270.0, 345.0), (18.0, 23.0), &[3, 4]),
    family(1, (645.0, 745.0), (735.0, 825.0), (0.72, 0.92), (330.0, 420.0), (18.0, 23.0), &[9]),
    family(1, (885.0, 985.0), (815.0, 915.0), (0.88, 1.12), (280.0, 370.0), (16.0, 21.0), &[0, 1]),
];

/// The hero stroke families: 11 strokes at `heroes = 1`.
const HERO_STROKES: [StrokeFamily; 9] = [
    family(1, (1180.0, 1340.0), (1015.0, 1095.0), (-0.24, -0.05), (440.0, 560.0), (42.0, 52.0), &[10]),
    family(1, (1280.0, 1440.0), (985.0, 1065.0), (0.10, 0.34), (380.0, 480.0), (42.0, 52.0), &[3]),
    family(1, (1180.0, 1340.0), (1180.0, 1275.0), (-0.62, -0.34), (390.0, 500.0), (40.0, 50.0), &[4]),
    family(2, (1060.0, 1240.0), (1170.0, 1340.0), (0.58, 0.86), (520.0, 680.0), (36.0, 46.0), &[2, 2]),
    family(1, (1260.0, 1420.0), (1265.0, 1365.0), (-0.30, -0.08), (460.0, 590.0), (38.0, 48.0), &[0, 1]),
    family(1, (1340.0, 1490.0), (960.0, 1120.0), (-1.05, -0.78), (440.0, 560.0), (34.0, 44.0), &[5, 1]),
    family(1, (1340.0, 1480.0), (1410.0, 1520.0), (-1.06, -0.78), (500.0, 640.0), (36.0, 46.0), &[0, 2]),
    family(1, (920.0, 1060.0), (1455.0, 1555.0), (-1.10, -0.82), (460.0, 580.0), (34.0, 44.0), &[6]),
    family(2, (1040.0, 1210.0), (1430.0, 1530.0), (1.38, 1.66), (420.0, 540.0), (34.0, 44.0), &[5, 0]),
];

/// An axis-aligned rectangle, from (x0, y0) to (x1, y1).
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    /// Pull x inside the rectangle's horizontal extent.
    pub fn clamp_x(&self, x: f64) -> f64 {
        constrain(x, self.x0, self.x1)
    }

    /// Pull y inside the rectangle's vertical extent.
    pub fn clamp_y(&self, y: f64) -> f64 {
        constrain(y, self.y0, self.y1)
    }
}

/// How far different kinds of mark may wander: each is the grid area grown by a fraction of a cell.
/// Polygons and shard points use the safe rectangle instead.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Cell centres after drift.
    pub cell: Rect,
    /// Ring centres after drift.
    pub ring: Rect,
    /// Centres of the extra shapes in chaotic cells.
    pub extra: Rect,
    /// Centres of shards that replace rings.
    pub shard_c: Rect,
}

/// Everything about one render that does not change while drawing. Python: the `Renderer` class.
pub struct Renderer {
    pub p: Params,
    pub seed: u64,
    pub noise: Noise,
    /// The palette after hue shift and saturation.
    pub palette: [Color; 11],
    pub ink: Color,
    pub paper: Color,

    // Grid layout.
    pub cols: u32,
    pub rows: u32,
    /// Cell size in px.
    pub cell: f64,
    /// Cell scale: cell size relative to the 141 px reference. Lengths in the drawing code are multiplied
    /// by this.
    pub cs: f64,
    /// Distance between neighbouring cell origins, horizontally and vertically.
    pub pitch_x: f64,
    pub pitch_y: f64,
    /// Top-left corner of the top-left cell.
    pub gx0: f64,
    pub gy0: f64,

    /// Marks never reach outside this: the image minus the part of the border `bleed` keeps clear.
    pub safe: Rect,
    pub bounds: Bounds,

    // Overlay mapping (see `mx` / `my`).
    fp_x0: f64,
    fp_y0: f64,
    fp_w: f64,
    fp_h: f64,
    ov_ax: f64,
    ov_ay: f64,
    ov_sx: f64,
    ov_sy: f64,
    /// Overlay length scale: the current grid footprint relative to the reference frame.
    pub l: f64,
}

impl Renderer {
    pub fn new(p: Params, seed: u64) -> Renderer {
        let cols = p.cols.max(1);
        let rows = p.rows.max(1);
        let b = p.border;

        // Grid layout: the largest square cells that fit both ways; then the pitch on each axis is
        // stretched so the grid spans the full width and height inside the border.
        let (span_x, span_y) = (W - 2.0 * b, H - 2.0 * b);
        let pitch = f64::min(
            span_x / (cols as f64 - 1.0 + p.cell_fill),
            span_y / (rows as f64 - 1.0 + p.cell_fill),
        );
        let cell = pitch * p.cell_fill;
        let pitch_x = if cols > 1 { (span_x - cell) / (cols as f64 - 1.0) } else { 0.0 };
        let pitch_y = if rows > 1 { (span_y - cell) / (rows as f64 - 1.0) } else { 0.0 };
        // A single column or row is centred instead.
        let gx0 = if cols > 1 { b } else { (W - cell) / 2.0 };
        let gy0 = if rows > 1 { b } else { (H - cell) / 2.0 };

        // `bleed` lets marks push a fraction of the way into the border.
        let e = b * (1.0 - p.bleed);
        let safe = Rect { x0: e, y0: e, x1: W - e, y1: H - e };
        // The grid area grown outward by k cells.
        let grown = |k: f64| Rect { x0: b + cell * k, y0: b + cell * k, x1: W - b - cell * k, y1: H - b - cell * k };
        let bounds = Bounds { cell: grown(0.23), ring: grown(0.2), extra: grown(0.3), shard_c: grown(0.33) };

        // Overlay transform: reference-frame coords → current grid footprint, mirrored toward whichever
        // corner the field focus points at.
        let (fx, fy) = match p.field {
            Field::Linear => (0.5 + 0.5 * p.field_angle.cos(), 0.5 + 0.5 * p.field_angle.sin()),
            _ => (p.focus_x, p.focus_y),
        };
        let fp_w = (cols as f64 - 1.0) * pitch_x + cell;
        let fp_h = (rows as f64 - 1.0) * pitch_y + cell;
        let mirror = |f: f64| if f >= 0.5 { 1.0 } else { -1.0 };

        Renderer {
            noise: Noise::new(seed),
            palette: p.palette_colors(),
            ink: p.ink.color(),
            paper: p.paper.color(),
            cols,
            rows,
            cell,
            cs: cell / REF_CELL,
            pitch_x,
            pitch_y,
            gx0,
            gy0,
            safe,
            bounds,
            fp_x0: gx0,
            fp_y0: gy0,
            fp_w,
            fp_h,
            ov_ax: lerp(1.0 - AX, AX, fx),
            ov_ay: lerp(1.0 - AY, AY, fy),
            ov_sx: mirror(fx) * p.spread,
            ov_sy: mirror(fy) * p.spread,
            l: fp_w.min(fp_h) / LEG_SPAN,
            seed,
            p,
        }
    }

    // ------------------------------------------------------------ render

    /// Render the image at `scale` (1 = 1710x1696). Python: `Renderer.render`.
    pub fn render(&self, scale: f64) -> Pixmap {
        let gw = (W * scale).round() as u32;
        let gh = (H * scale).round() as u32;
        let mut pixmap = Pixmap::new(gw, gh).expect("image size must not be zero");

        self.paint_paper(&mut pixmap, scale);
        // Each layer draws from its own random stream (k = 1..5), so changing one layer's randomness does
        // not reshuffle the others.
        let haze = self.haze_layer(gw, gh, scale); // stream 1
        pixmap.draw_pixmap(0, 0, haze.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        let mut canvas = Canvas::new(pixmap, scale);
        let mut rng = rng::stream(self.seed, 2);
        for r in 0..self.rows {
            for c in 0..self.cols {
                self.draw_cell(&mut canvas, &mut rng, c, r);
            }
        }
        self.shatter_nest(&mut canvas, &mut rng::stream(self.seed, 3));
        self.mid_field_strokes(&mut canvas, &mut rng::stream(self.seed, 4));
        self.hero_strokes(&mut canvas, &mut rng::stream(self.seed, 5));
        let mut pixmap = canvas.into_pixmap();
        self.add_grain(&mut pixmap);
        pixmap
    }

    // ------------------------------------------------------------ colour

    /// Choose a colour for a mark in a cell at field position (u, v), near (x, y). Python: `pick_color`.
    ///
    /// With `allow_black`, the mark may stay ink: the chance of colour rises toward the chaotic corner and
    /// with `color_amount`. Calm-side marks get the warm accent colours; others draw from the edge pool, or
    /// the richer nest pool in the chaos core. A quarter of the time the colour comes from 2D noise instead,
    /// so neighbouring marks share colours in patches.
    #[allow(clippy::too_many_arguments)]
    fn pick_color(&self, rng: &mut Rng, u: f64, v: f64, x: f64, y: f64, allow_black: bool, in_nest: bool) -> Color {
        let core = self.chaos_core(u, v);
        let edge = 0.5 * (u + v);
        if allow_black {
            let p_color = (0.18 + 0.36 * edge.max(0.0).powf(1.1) + 0.58 * core) * self.p.color_amount;
            if rng.random::<f64>() > constrain(p_color, 0.0, 0.96) {
                return self.ink;
            }
        }
        if u + v < 0.55 {
            return self.palette[*TL_ACCENT_COLORS.choose(rng).unwrap()];
        }
        let pool = if in_nest { NEST_COLORS } else { EDGE_COLORS };
        if rng.random::<f64>() < 0.24 {
            let n = self.noise.get2(x * 0.0026 + 13.0, y * 0.0026 + 29.0);
            let idx = ((n * pool.len() as f64) as usize).min(pool.len() - 1);
            return self.palette[pool[idx]];
        }
        self.palette[*pool.choose(rng).unwrap()]
    }

    // ------------------------------------------------------------ cells

    /// Draw cell (c, r): its concentric rings, some replaced by shards in the chaos core, plus extra shapes
    /// piled on in disordered cells. Python: `_draw_cell`.
    fn draw_cell(&self, canvas: &mut Canvas, rng: &mut Rng, c: u32, r: u32) {
        let p = &self.p;
        let (b, cs, cell) = (&self.bounds, self.cs, self.cell);
        let (u, v) = self.field_uv(c, r);
        let gd = self.geom_disorder(u, v);
        let core = self.chaos_core(u, v);

        // The cell's centre, drifted off its grid position more as disorder grows.
        let base_cx = self.gx0 + c as f64 * self.pitch_x + cell / 2.0;
        let base_cy = self.gy0 + r as f64 * self.pitch_y + cell / 2.0;
        let max_shift = (2.0 + gd * 28.0 * p.drift) * cs;
        let cx = b.cell.clamp_x(base_cx + rng.random_range(-max_shift..=max_shift));
        let cy = b.cell.clamp_y(base_cy + rng.random_range(-max_shift..=max_shift));

        // Stroke width rises from weight_min to weight_max with progress toward chaos.
        let prog = constrain(0.5 * u + 0.5 * v + 0.25 * u * v, 0.0, 1.0);
        let cell_w = lerp(p.weight_min, p.weight_max, prog.powf(0.88)) * cs.sqrt();

        // Calm cells sometimes get an extra ring (always the top three of the first column).
        let base_rings = p.rings as usize;
        let extra_ring = gd < 0.22 && ((c == 0 && r < 3) || rng.random::<f64>() < 0.36);
        let rings = if extra_ring { base_rings + 1 } else { base_rings };
        let inner = cell * p.inner_size * if extra_ring { 27.0 / 33.0 } else { 1.0 };
        let inset = (cell - inner) / (2.0 * rings.saturating_sub(1).max(1) as f64);

        // Calm cells: maybe one coloured accent ring (outer, or inner and sometimes the one outside it).
        let calm = u < 0.45 && v < 0.45 && gd < 0.36;
        let mut accent: Option<(Color, usize, bool)> = None; // (colour, ring, double the inner ring)
        if calm && !(c == 0 && r == 0) && rng.random::<f64>() < p.calm_accent {
            let pool = if c <= 2 && r <= 2 { TL_WARM_COLORS } else { TL_ACCENT_COLORS };
            let color = self.palette[*pool.choose(rng).unwrap()];
            let ring = if rng.random::<f64>() < 0.44 { 0 } else { rings.saturating_sub(1) };
            let double_inner = ring + 1 == rings && rng.random::<f64>() < 0.45;
            accent = Some((color, ring, double_inner));
        }

        // Middle cells: maybe force one ring (often the outer one) to take colour.
        let mut forced: Option<usize> = None;
        if !calm && core < 0.55 {
            let force_p = if r <= 2 { 0.52 } else { 0.74 } * p.color_amount.min(1.3);
            if rng.random::<f64>() < force_p {
                forced = Some(if rng.random::<f64>() < 0.55 {
                    0
                } else {
                    rng.random_range(1.0..=(rings as f64).max(1.0)) as usize
                });
            }
        }

        let ca = p.color_amount;
        for i in 0..rings {
            let s = cell - 2.0 * inset * i as f64; // this ring's size
            if s < 18.0 * cs.min(1.0) {
                break; // too small to draw
            }
            let ring_frac = if rings > 1 { i as f64 / (rings - 1) as f64 } else { 0.0 };
            let is_outer = i == 0;
            let is_inner = i + 2 >= rings;

            // Colour: calm cells are ink except their accent; the chaos core is nearly all colour; in
            // between, the chance of colour rises with disorder and core, favouring the outer rings.
            let col = if calm {
                match accent {
                    Some((color, ring, double_inner)) if i == ring || (double_inner && i + 2 == rings) => color,
                    _ => self.ink,
                }
            } else if core > 0.58 {
                if rng.random::<f64>() < 0.05 { self.ink } else { self.pick_color(rng, u, v, cx, cy, false, true) }
            } else {
                let upper_bias = if r <= 3 { -0.10 } else { 0.0 };
                let base_p = (0.11 + 0.30 * gd + 0.66 * core + upper_bias) * ca;
                let boost = if is_outer { 0.15 } else if is_inner { 0.10 } else { -0.08 };
                let chance = constrain(base_p + boost * ca.min(1.0), 0.05 * ca.min(1.0), 0.94);
                if forced == Some(i) || rng.random::<f64>() < chance {
                    self.pick_color(rng, u, v, cx, cy, false, core > 0.3)
                } else {
                    self.ink
                }
            };

            // In the chaos core a ring may shatter into a shard instead.
            if core > 0.52 && rng.random::<f64>() < core * 0.88 * p.shatter {
                let edges = if rng.random::<f64>() < 0.45 { 2 } else { 3 };
                let sx = b.shard_c.clamp_x(cx + rng.random_range(-46.0..=46.0) * cs);
                let sy = b.shard_c.clamp_y(cy + rng.random_range(-46.0..=46.0) * cs);
                let rad = s * rng.random_range(0.45..=0.74);
                let w = cell_w * rng.random_range(0.95..=1.25);
                self.shard(canvas, rng, sx, sy, rad, edges, w, col);
                continue;
            }

            // Inner rings of disordered cells may lose a side.
            let sides = p.sides as usize;
            let drop_side = is_inner && gd > 0.28 && rng.random::<f64>() < (gd - 0.2) * 1.45 * p.triangles;
            let sides = if drop_side { sides.saturating_sub(1).max(3) } else { sides };

            // Each ring drifts, twists, jitters and overshoots more as disorder grows (inner rings most).
            let ring_shift = gd * (12.0 + 22.0 * ring_frac) * p.drift * cs;
            let rx = b.ring.clamp_x(cx + rng.random_range(-ring_shift..=ring_shift));
            let ry = b.ring.clamp_y(cy + rng.random_range(-ring_shift..=ring_shift));
            let rot_amp = 0.008 + gd.powf(1.25) * (0.36 + 0.62 * ring_frac) * p.rotation;
            let rot = rng.random_range(-rot_amp..=rot_amp);
            let jit = (if gd < 0.14 { 1.1 } else { 1.7 }
                + gd.powf(1.12) * (20.0 + 18.0 * ring_frac)
                + if is_inner && gd > 0.14 { 2.0 } else { 0.0 })
                * p.corner_jitter
                * cs;
            let rad = (s / 2.0) * (1.0 + rng.random_range(-0.08..=0.16) * gd);
            let over = if gd < 0.16 { rng.random_range(-0.8..=2.5) } else { rng.random_range(2.0..=6.0 + gd * 19.0) }
                * p.overshoot
                * cs;
            let w = cell_w * if is_outer { rng.random_range(1.0..=1.16) } else { rng.random_range(0.88..=1.08) };
            let taper = constrain(0.16 + gd * 0.54, 0.16, 0.66);
            self.poly(canvas, rng, (rx, ry), rad, sides, rot, jit, over, w, col, taper);
        }

        // Disordered cells get extra shards and small polygons piled on.
        if gd > 0.38 {
            let n_extra = ((gd.powf(1.65) * 3.0 + core.powf(1.15) * 2.8 + rng.random::<f64>() * gd * 1.5) * p.extras) as usize;
            for _ in 0..n_extra {
                let ex = b.extra.clamp_x(cx + rng.random_range(-52.0..=52.0) * gd * cs);
                let ey = b.extra.clamp_y(cy + rng.random_range(-52.0..=52.0) * gd * cs);
                let col = if core > 0.42 {
                    if rng.random::<f64>() < 0.06 { self.ink } else { self.pick_color(rng, u, v, ex, ey, false, true) }
                } else {
                    self.pick_color(rng, u, v, ex, ey, true, false)
                };
                let w = cell_w * rng.random_range(0.95..=1.3);
                if core > 0.36 || rng.random::<f64>() < 0.48 {
                    let rad = rng.random_range(44.0..=108.0) * cs;
                    let edges = if rng.random::<f64>() < 0.58 { 3 } else { 2 };
                    self.shard(canvas, rng, ex, ey, rad, edges, w, col);
                } else {
                    let rad = rng.random_range(30.0..=68.0) * cs;
                    let sides = if rng.random::<f64>() < 0.55 { 3 } else { 4 };
                    let rot = rng.random_range(0.0..=TAU);
                    let (jit, over) = ((12.0 + gd * 24.0) * cs, (5.0 + gd * 16.0) * cs);
                    self.poly(canvas, rng, (ex, ey), rad, sides, rot, jit, over, w, col, 0.56);
                }
            }
        }
    }

    /// A hand-drawn polygon: `sides` corners around (cx, cy), each jittered, joined by marker strokes that
    /// overshoot the corners. Python: `_poly`.
    #[allow(clippy::too_many_arguments)]
    fn poly(
        &self,
        canvas: &mut Canvas,
        rng: &mut Rng,
        (cx, cy): (f64, f64),
        rad: f64,
        sides: usize,
        rot: f64,
        jit: f64,
        over: f64,
        w: f64,
        col: Color,
        taper: f64,
    ) {
        if sides == 0 {
            return;
        }
        // Start angle and corner radius, so that `rad` is the half-width of the shape. Squares sit level;
        // triangles and other shapes point roughly up, with a random lean.
        let (base, rr) = match sides {
            4 => (-PI * 0.75, rad * 2f64.sqrt()),
            3 => (-FRAC_PI_2 + rng.random_range(-0.6..=0.6), rad * 1.18),
            _ => (-FRAC_PI_2 + rng.random_range(-0.3..=0.3), rad / (PI / sides as f64).cos()),
        };
        let s = self.safe;
        let pts: Vec<(f64, f64)> = (0..sides)
            .map(|i| {
                let a = base + rot + TAU * i as f64 / sides as f64;
                (
                    s.clamp_x(cx + a.cos() * rr + rng.random_range(-jit..=jit)),
                    s.clamp_y(cy + a.sin() * rr + rng.random_range(-jit..=jit)),
                )
            })
            .collect();
        for i in 0..sides {
            let (x1, y1) = pts[i];
            let (x2, y2) = pts[(i + 1) % sides];
            let ln = nonzero((x2 - x1).hypot(y2 - y1));
            let (ux, uy) = ((x2 - x1) / ln, (y2 - y1) / ln);
            let o1 = over * rng.random_range(0.3..=1.25);
            let o2 = over * rng.random_range(0.3..=1.25);
            let w = w * rng.random_range(0.92..=1.08);
            self.marker(canvas, rng, (x1 - ux * o1, y1 - uy * o1), (x2 + ux * o2, y2 + uy * o2), col, w, 0.96, taper);
        }
    }

    /// A shard: 2 or 3 edges of a broken, irregular triangle around (cx, cy). Python: `_shard`.
    #[allow(clippy::too_many_arguments)]
    fn shard(&self, canvas: &mut Canvas, rng: &mut Rng, cx: f64, cy: f64, rad: f64, edges: usize, w: f64, col: Color) {
        let s = self.safe;
        let start = rng.random_range(0.0..=TAU);
        let pts: Vec<(f64, f64)> = (0..3)
            .map(|i| {
                let a = start + TAU * i as f64 / 3.0 + rng.random_range(-0.45..=0.45);
                let rr = rad * rng.random_range(0.65..=1.2);
                (s.clamp_x(cx + a.cos() * rr), s.clamp_y(cy + a.sin() * rr))
            })
            .collect();
        for i in 0..edges.min(3) {
            let (x1, y1) = pts[i];
            let (x2, y2) = pts[(i + 1) % 3];
            let ln = nonzero((x2 - x1).hypot(y2 - y1));
            let (ux, uy) = ((x2 - x1) / ln, (y2 - y1) / ln);
            // Overshoot past the corners, scaled with the cell size. (Python writes the factor as
            // `min(max(1, cs), cs)`, with a comment saying it should never grow past the reference size,
            // but that expression is always just `cs`; this keeps what Python actually does.)
            let o1 = rng.random_range(10.0..=30.0) * self.cs;
            let o2 = rng.random_range(10.0..=30.0) * self.cs;
            let a = (s.clamp_x(x1 - ux * o1), s.clamp_y(y1 - uy * o1));
            let b = (s.clamp_x(x2 + ux * o2), s.clamp_y(y2 + uy * o2));
            let w = w * rng.random_range(0.88..=1.15);
            self.marker(canvas, rng, a, b, col, w, 0.92, 0.62);
        }
    }

    // ------------------------------------------------------------ overlays
    //
    // The overlay strokes were placed by hand in the reference frame (see LEG_X0 etc.); `overlay` maps them
    // onto the current grid with `mx` / `my` and scales their width by `l`.

    /// A marker stroke given in reference-frame coordinates. Python: `_overlay`.
    #[allow(clippy::too_many_arguments)]
    fn overlay(&self, canvas: &mut Canvas, rng: &mut Rng, (x1, y1): (f64, f64), (x2, y2): (f64, f64), col: Color, w: f64, alpha: f64, taper: f64) {
        let (a, b) = ((self.mx(x1), self.my(y1)), (self.mx(x2), self.my(y2)));
        self.marker(canvas, rng, a, b, col, w * self.l, alpha, taper);
    }

    /// The shatter nest: a tangle of short, thick, mostly coloured strokes around the chaos focus, many
    /// crossed by a second stroke. Python: `_shatter_nest`.
    fn shatter_nest(&self, canvas: &mut Canvas, rng: &mut Rng) {
        // Keep stroke ends inside the nest's region of the reference frame.
        let cx = |x: f64| constrain(x, 780.0, 1648.0);
        let cy = |y: f64| constrain(y, 800.0, 1665.0);
        for _ in 0..self.p.nest {
            // A centre biased toward the far corner of the region (the power < 1 pushes values up).
            let rx = lerp(900.0, 1615.0, rng.random::<f64>().powf(0.74));
            let ry = lerp(940.0, 1625.0, rng.random::<f64>().powf(0.74));
            // Thin out the near corner, so the nest fades in rather than starting with a hard edge.
            if (rx - 900.0) + (ry - 940.0) < 340.0 && rng.random::<f64>() < 0.76 {
                continue;
            }
            let col = if rng.random::<f64>() < 0.04 { self.ink } else { self.palette[*NEST_COLORS.choose(rng).unwrap()] };
            let a = rng.random_range(0.0..=TAU);
            let ln = rng.random_range(95.0..=225.0);
            let w = rng.random_range(14.0..=22.0);
            let (x1, y1) = (cx(rx - a.cos() * ln * 0.5), cy(ry - a.sin() * ln * 0.5));
            let (x2, y2) = (cx(rx + a.cos() * ln * 0.5), cy(ry + a.sin() * ln * 0.5));
            self.overlay(canvas, rng, (x1, y1), (x2, y2), col, w, 0.93, 0.62);

            // About half the strokes get a shorter crossing stroke in the same colour.
            if rng.random::<f64>() < 0.48 {
                let turn = rng.random_range(0.65..=1.5) * if rng.random::<f64>() < 0.5 { 1.0 } else { -1.0 };
                let a2 = a + turn;
                let ln2 = ln * rng.random_range(0.55..=0.92);
                let mx = lerp(x1, x2, rng.random_range(0.2..=0.8));
                let my = lerp(y1, y2, rng.random_range(0.2..=0.8));
                let w2 = w * rng.random_range(0.86..=1.05);
                let a = (cx(mx - a2.cos() * ln2 * 0.5), cy(my - a2.sin() * ln2 * 0.5));
                let b = (cx(mx + a2.cos() * ln2 * 0.5), cy(my + a2.sin() * ln2 * 0.5));
                self.overlay(canvas, rng, a, b, col, w2, 0.92, 0.62);
            }
        }
    }

    /// Up to four medium strokes that reach from the chaos into the middle of the grid, so colour does not
    /// stop abruptly. Python: `_mid_field_strokes`.
    fn mid_field_strokes(&self, canvas: &mut Canvas, rng: &mut Rng) {
        for f in MID_STROKES.iter().take(self.p.mid_strokes as usize) {
            let (c, a, ln) = (f.centre(rng), uniform(rng, f.angle), uniform(rng, f.length));
            let col = self.palette[*f.colors.choose(rng).unwrap()];
            let w = uniform(rng, f.width);
            let (dx, dy) = (a.cos() * ln * 0.5, a.sin() * ln * 0.5);
            self.overlay(canvas, rng, (c.0 - dx, c.1 - dy), (c.0 + dx, c.1 + dy), col, w, 0.95, 0.54);
        }
    }

    /// The hero strokes: giant sweeping strokes across the chaos region, drawn last and in shuffled order
    /// so the families overlap each other unpredictably. Python: `_hero_strokes`.
    fn hero_strokes(&self, canvas: &mut Canvas, rng: &mut Rng) {
        let cx = |x: f64| constrain(x, 740.0, 1645.0);
        let cy = |y: f64| constrain(y, 790.0, H + 30.0);
        let mut strokes = Vec::new();
        for f in HERO_STROKES {
            // Python's round() rounds halves to even (2.5 -> 2), so round_ties_even keeps the same counts.
            let count = (f.count as f64 * self.p.heroes).round_ties_even() as usize;
            for i in 0..count {
                let (c, a, ln) = (f.centre(rng), uniform(rng, f.angle), uniform(rng, f.length));
                let w = uniform(rng, f.width) * self.p.hero_width;
                let col = self.palette[f.colors[i % f.colors.len()]]; // cycle through the family's colours
                let (dx, dy) = (a.cos() * ln * 0.5, a.sin() * ln * 0.5);
                strokes.push(((cx(c.0 - dx), cy(c.1 - dy)), (cx(c.0 + dx), cy(c.1 + dy)), w, col));
            }
        }
        strokes.shuffle(rng);
        for (a, b, w, col) in strokes {
            self.overlay(canvas, rng, a, b, col, w, 0.90, 0.48);
        }
    }

    // ------------------------------------------------------------ haze

    /// The pastel haze: translucent pastel triangles and circles washed behind the chaos region, drawn on
    /// their own transparent layer, then faded out softly before the border. Python: `_pastel_haze`.
    fn haze_layer(&self, width: u32, height: u32, scale: f64) -> Pixmap {
        let layer = Pixmap::new(width, height).expect("image size must not be zero");
        let mut canvas = Canvas::new(layer, scale);
        let mut rng = rng::stream(self.seed, 1);
        let (p, l) = (&self.p, self.l);

        // Triangles ("facets"), in two clusters: a tall band on the right and a wide band along the bottom
        // (positions in the reference frame, mapped onto the grid like the overlays).
        for _ in 0..(82.0 * p.haze).round_ties_even() as usize {
            let right = rng.random::<f64>() < 0.48;
            let cx = self.mx(if right { rng.random_range(1340.0..=W + 150.0) } else { rng.random_range(760.0..=W + 130.0) });
            let cy = self.my(if right { rng.random_range(500.0..=H + 120.0) } else { rng.random_range(1200.0..=H + 150.0) });
            let [r, g, b] = HAZE_COLORS.choose(&mut rng).unwrap().map(f64::from);
            let rad = rng.random_range(140.0..=360.0) * l;
            let a0 = rng.random_range(0.0..=TAU);
            let color = rgba(r, g, b, rng.random_range(0.032..=0.068));
            let corners: Vec<(f64, f64)> = (0..3)
                .map(|k| {
                    let a = a0 + TAU * k as f64 / 3.0 + rng.random_range(-0.4..=0.4);
                    let rr = rad * rng.random_range(0.6..=1.2);
                    (cx + a.cos() * rr, cy + a.sin() * rr)
                })
                .collect();
            canvas.polygon(corners, color);
        }
        // Soft round blooms toward the chaos corner.
        for _ in 0..(34.0 * p.haze).round_ties_even() as usize {
            let cx = self.mx(rng.random_range(1160.0..=W + 90.0));
            let cy = self.my(rng.random_range(940.0..=H + 90.0));
            let [r, g, b] = HAZE_COLORS.choose(&mut rng).unwrap().map(f64::from);
            let color = rgba(r, g, b, rng.random_range(0.028..=0.055));
            canvas.circle(cx, cy, rng.random_range(55.0..=175.0) * l, color);
        }

        // Fade the layer out toward the border: multiply every pixel by a mask that is 1 well inside the
        // safe rectangle (inset by FEATHER) and falls smoothly to 0 outside it.
        let mut layer = canvas.into_pixmap();
        let s = self.safe;
        let column_keep: Vec<f64> =
            (0..width).map(|x| blurred_box((x as f64 + 0.5) / scale, s.x0 + FEATHER, s.x1 - FEATHER)).collect();
        let row_keep: Vec<f64> =
            (0..height).map(|y| blurred_box((y as f64 + 0.5) / scale, s.y0 + FEATHER, s.y1 - FEATHER)).collect();
        for (i, px) in layer.data_mut().chunks_exact_mut(4).enumerate() {
            let keep = column_keep[i % width as usize] * row_keep[i / width as usize];
            // The bytes are premultiplied by alpha, so fading means scaling all four of them.
            for v in px.iter_mut() {
                *v = (*v as f64 * keep).round() as u8;
            }
        }
        layer
    }

    // ------------------------------------------------------------ marker

    /// One bristled felt-tip / paint-marker stroke from `a` to `b`, `w` px wide. `alpha` is its opacity
    /// before the `opacity` parameter; `taper_amt` how much it narrows at the ends before `taper`.
    /// Python: `marker`.
    ///
    /// A stroke is built in three passes over a list of points along a slightly bowed, wobbling centre
    /// line, each with its own half-width:
    /// 1. overlapping translucent circular dabs, each with a slightly varied colour: the body;
    /// 2. bristle ribs: lighter and darker lines and dots running along it at fixed offsets;
    /// 3. splatter specks just outside its edges.
    #[allow(clippy::too_many_arguments)]
    pub fn marker(
        &self,
        canvas: &mut Canvas,
        rng: &mut Rng,
        (x1, y1): (f64, f64),
        (x2, y2): (f64, f64),
        col: Color,
        w: f64,
        alpha: f64,
        taper_amt: f64,
    ) {
        let p = &self.p;
        let base_alpha = alpha;
        let alpha = alpha * p.opacity;
        let taper_amt = (taper_amt * p.taper).min(0.95);
        let ln = nonzero((x2 - x1).hypot(y2 - y1));
        let big = w > 24.0; // hero-sized
        let med = w > 12.0;
        let is_ink = col == self.ink;

        // Shape of the whole stroke: spacing of the points, how much it bows, where its noise starts, and
        // how off-centre its widest point is.
        let step = f64::max(1.3, w * if big { 0.19 } else { 0.22 });
        let bow = rng.random_range(-1.0..=1.0)
            * f64::min(if big { 18.0 } else { 6.5 }, ln * if big { 0.032 } else { 0.024 })
            * p.wobble;
        let nz = rng.random_range(0.0..=1000.0);
        let asym = rng.random_range(0.42..=0.58);

        // Shorten the stroke so its full painted extent (half-width, bow, wobble, specks) stays inside the
        // safe rectangle.
        let margin = w * 0.63
            + bow.abs()
            + if big { 5.2 } else { 2.8 } * p.wobble * 0.5
            + if p.specks > 0.0 { if big { 9.6 } else { 6.2 } } else { 0.0 };
        let s = self.safe;
        let inner = Rect { x0: s.x0 + margin, y0: s.y0 + margin, x1: s.x1 - margin, y1: s.y1 - margin };
        if inner.x0 >= inner.x1 || inner.y0 >= inner.y1 {
            return;
        }
        let Some([x1, y1, x2, y2]) = clip_segment([x1, y1, x2, y2], inner) else {
            return; // entirely outside
        };
        let ln = (x2 - x1).hypot(y2 - y1);
        if ln < w * 0.6 {
            return; // too short to read as a stroke
        }
        let (nx, ny) = (-(y2 - y1) / ln, (x2 - x1) / ln); // unit normal: "sideways" across the stroke
        let n = (ln / step).ceil().max(2.0) as usize;

        // The points along the stroke: (x, y, half-width).
        let wob_amp = if big { 5.2 } else if med { 2.8 } else { 2.3 } * p.wobble;
        let tpow = if big { 0.46 } else { 0.34 };
        let apow = asym / 0.5;
        let noise = &self.noise;
        let pts: Vec<(f64, f64, f64)> = (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                // Sideways displacement: the bow (largest mid-stroke) plus a noisy tremor.
                let wob = (t * PI).sin() * bow + (noise.get1(nz + t * ln * 0.018) - 0.5) * wob_amp;
                // Width: a spindle that narrows toward both ends, times a slow noisy swell.
                let s_curve = (t.powf(apow) * PI).sin();
                let taper = (1.0 - taper_amt) + taper_amt * s_curve.max(0.001).powf(tpow);
                let swell = if big {
                    0.74 + 0.52 * noise.get1(nz + 50.0 + t * ln * 0.014)
                } else {
                    0.82 + 0.36 * noise.get1(nz + 50.0 + t * ln * 0.038)
                };
                (lerp(x1, x2, t) + nx * wob, lerp(y1, y2, t) + ny * wob, w * 0.5 * taper * swell)
            })
            .collect();

        let [cr, cg, cb] = col.map(f64::from);
        let ink = self.ink.map(f64::from);

        // 1. The body: overlapping circular dabs. Ink drifts between greenish, bluish and reddish blacks
        //    along the stroke (following noise); colours jitter a little around the pigment.
        let dab_a = f64::min(1.0, if big { 0.36 } else if med { 0.48 } else { 0.54 } * alpha);
        for (i, &(x, y, rr)) in pts.iter().enumerate() {
            let (r, g, b) = if is_ink {
                let tint = noise.get1(nz + i as f64 * 0.35);
                let mut j = |lo: f64, hi: f64| rng.random_range(lo..=hi);
                if tint < 0.33 {
                    (ink[0] - 6.0 + j(-5.0, 8.0), ink[1] + 8.0 + j(-6.0, 10.0), ink[2] - 6.0 + j(-5.0, 8.0))
                } else if tint < 0.66 {
                    (ink[0] - 4.0 + j(-5.0, 8.0), ink[1] - 4.0 + j(-5.0, 8.0), ink[2] + 12.0 + j(-6.0, 10.0))
                } else {
                    (ink[0] + 10.0 + j(-6.0, 10.0), ink[1] - 6.0 + j(-5.0, 8.0), ink[2] + 4.0 + j(-6.0, 10.0))
                }
            } else {
                let h = rng.random_range(-10.0..=10.0); // a warm/cool shift shared by red and green
                (
                    cr + h + rng.random_range(-5.0..=5.0),
                    cg + h * 0.65 + rng.random_range(-5.0..=5.0),
                    cb + rng.random_range(-7.0..=9.0),
                )
            };
            canvas.circle(x, y, rr, rgba(r, g, b, dab_a));
        }

        // 2. Bristle ribs: `lanes` lines across the stroke, alternately darker and lighter. Medium and big
        //    strokes get a continuous thin line per lane; every stroke gets a dotted line of small dabs.
        let lanes = if big { 5 } else if med { 3 } else { 2 };
        let bg = p.bristle;
        for lane_i in 0..lanes {
            // Offset across the stroke, as a fraction of the local half-width.
            let lane = (lane_i as f64 / (lanes - 1) as f64 - 0.5) * if big { 1.28 } else { 0.92 };
            let light = lane_i % 2 == 1;
            if big || med {
                let color = if light {
                    let bst = if is_ink { 26.0 } else { 44.0 };
                    rgba(cr + bst, cg + bst, cb + bst, if big { 0.16 } else { 0.12 } * alpha * bg)
                } else {
                    let dim = if is_ink { 0.62 } else { 0.72 };
                    rgba(cr * dim, cg * dim, cb * dim, if big { 0.22 } else { 0.16 } * alpha * bg)
                };
                if pts.len() > 3 {
                    // Skip the first and last points, where the stroke is narrowest.
                    let line = pts[1..pts.len() - 1].iter().map(|&(x, y, rr)| (x + nx * lane * rr, y + ny * lane * rr));
                    canvas.polyline(line, f64::max(1.0, w * if big { 0.085 } else { 0.11 }), color);
                }
            }
            let dot_color = if light {
                let bst = if is_ink { 32.0 } else { 50.0 };
                rgba(cr + bst, cg + bst, cb + bst, if big { 0.16 } else { 0.15 } * alpha * bg)
            } else {
                let dim = if is_ink { 0.65 } else { 0.70 };
                rgba(cr * dim, cg * dim, cb * dim, if big { 0.19 } else { 0.18 } * alpha * bg)
            };
            for &(x, y, rr) in pts[1..pts.len() - 1].iter().step_by(if big { 1 } else { 2 }) {
                if rng.random::<f64>() < 0.28 {
                    continue; // gaps in the dotted line
                }
                let off = (lane + rng.random_range(-0.1..=0.1)) * rr;
                let bx = x + nx * off + rng.random_range(-1.2..=1.2);
                let by = y + ny * off + rng.random_range(-1.2..=1.2);
                let size = if big { rng.random_range(0.11..=0.22) } else { rng.random_range(0.14..=0.24) };
                canvas.circle(bx, by, f64::max(0.8, rr * size), dot_color);
            }
        }

        // 3. Splatter specks just outside the edges, more on long strokes.
        let n_specks = (ln * if big { 0.03 } else { 0.055 } * p.specks * base_alpha) as usize;
        for _ in 0..n_specks {
            let &(x, y, rr) = pts.choose(rng).expect("a stroke has at least 3 points");
            let side = if rng.random::<f64>() < 0.5 { -1.0 } else { 1.0 };
            let off = rr + rng.random_range(0.8..=if big { 7.5 } else { 4.6 });
            let radius = rng.random_range(0.7..=if big { 2.1 } else { 1.6 });
            let color = if is_ink {
                rgba(92.0, 94.0, 90.0, rng.random_range(0.14..=0.30))
            } else {
                rgba(cr * 0.72 + 48.0, cg * 0.72 + 48.0, cb * 0.72 + 48.0, rng.random_range(0.14..=0.28))
            };
            canvas.circle(x + nx * side * off, y + ny * side * off, radius, color);
        }
    }

    // ------------------------------------------------------------ surface

    /// Fill the image with paper: the paper colour, plus soft blotches ("mottle", from 2D noise), a faint
    /// diagonal tone shift, and fine per-pixel noise. Python: `_paper`.
    fn paint_paper(&self, pixmap: &mut Pixmap, scale: f64) {
        let (gw, gh) = (pixmap.width() as usize, pixmap.height() as usize);
        let mut rng = rng::stream(self.seed, 6);

        // The blotches and tone change slowly, so they are worked out once per 2x2 block of pixels (a
        // quarter of the noise lookups) and shared by the 4 pixels in the block. The noise is sampled in
        // full-size coordinates (x / scale), so the blotches are the same size at any scale.
        let (bw, bh) = (gw.div_ceil(2), gh.div_ceil(2));
        let mut block_delta = vec![[0.0f64; 3]; bw * bh];
        for by in 0..bh {
            for bx in 0..bw {
                let (x, y) = ((bx * 2) as f64, (by * 2) as f64);
                let n = self.noise.get2(x / scale * 0.0025, y / scale * 0.0025);
                let mottle = (n - 0.5) * 11.0 * self.p.mottle;
                // Slightly warmer toward the bottom-left, cooler toward the top-right.
                let tone = (y / gh as f64 - x / gw as f64) * 3.5;
                block_delta[by * bw + bx] = [mottle + tone, mottle + tone * 0.7, mottle - 1.2 + tone * 0.5];
            }
        }

        // `data_mut` is the raw pixel bytes: 4 per pixel (red, green, blue, alpha), row by row.
        for (i, px) in pixmap.data_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % gw, i / gw);
            let delta = block_delta[(y / 2) * bw + x / 2];
            let fine = rng.random_range(-2.0..=2.0); // the same for all three channels: brightness only
            for ch in 0..3 {
                px[ch] = to_channel(self.paper[ch] as f64 + delta[ch] + fine);
            }
            px[3] = 255; // opaque
        }
    }

    /// Add film grain: random brightness noise on every pixel of the finished image. Python: `_grain`.
    fn add_grain(&self, pixmap: &mut Pixmap) {
        let a = 4.0 * self.p.grain;
        if a == 0.0 {
            return;
        }
        let mut rng = rng::stream(self.seed, 7);
        // Every pixel is opaque by now, so the bytes are plain RGB (tiny-skia stores colours
        // premultiplied by alpha, which only matters for pixels that are not fully opaque).
        for px in pixmap.data_mut().chunks_exact_mut(4) {
            let n = rng.random_range(-a..=a);
            for ch in 0..3 {
                px[ch] = to_channel(px[ch] as f64 + n);
            }
        }
    }

    // ------------------------------------------------------------ overlay mapping

    /// Map an x coordinate from the reference frame onto the current grid footprint.
    pub fn mx(&self, x: f64) -> f64 {
        let g = (x - LEG_X0) / LEG_SPAN;
        self.fp_x0 + (self.ov_ax + (g - AX) * self.ov_sx) * self.fp_w
    }

    /// Map a y coordinate from the reference frame onto the current grid footprint.
    pub fn my(&self, y: f64) -> f64 {
        let g = (y - LEG_Y0) / LEG_SPAN;
        self.fp_y0 + (self.ov_ay + (g - AY) * self.ov_sy) * self.fp_h
    }

    // ------------------------------------------------------------ fields

    /// How far cell (c, r) is along the order→chaos gradient, as (u, v). See `Field`.
    pub fn field_uv(&self, c: u32, r: u32) -> (f64, f64) {
        let p = &self.p;
        let cu = if self.cols > 1 { c as f64 / (self.cols as f64 - 1.0) } else { 0.5 };
        let cv = if self.rows > 1 { r as f64 / (self.rows as f64 - 1.0) } else { 0.5 };
        match p.field {
            Field::Radial => {
                let d = (cu - p.focus_x).hypot(cv - p.focus_y);
                let dmax = p.focus_x.max(1.0 - p.focus_x).hypot(p.focus_y.max(1.0 - p.focus_y));
                let t = 1.0 - d / if dmax == 0.0 { 1.0 } else { dmax };
                (t, t)
            }
            Field::Linear => {
                let (ca, sa) = (p.field_angle.cos(), p.field_angle.sin());
                let t = 0.5 + ((cu - 0.5) * ca + (cv - 0.5) * sa) / (ca.abs() + sa.abs());
                (t, t)
            }
            Field::Corner => {
                let u = if p.focus_x == 1.0 { cu } else { 1.0 - (cu - p.focus_x).abs() };
                let v = if p.focus_y == 1.0 { cv } else { 1.0 - (cv - p.focus_y).abs() };
                (u, v)
            }
        }
    }

    /// Geometric disorder (0..1): how messy the shapes are.
    pub fn geom_disorder(&self, u: f64, v: f64) -> f64 {
        let (u, v) = (u.max(0.0), v.max(0.0));
        let d = 0.56 * u.powf(1.2) + 0.56 * v.powf(1.2) + 0.38 * (u * v).powf(0.95);
        constrain(d * self.p.disorder, 0.0, 1.0)
    }

    /// Chaos core (0..1): where colour and shattering take over. High only where both u and v are high.
    pub fn chaos_core(&self, u: f64, v: f64) -> f64 {
        smoothstep(self.p.chaos_start, self.p.chaos_end, u.max(0.0) * v.max(0.0).powf(1.35))
    }
}

// ------------------------------------------------------------------ maths helpers

/// Clamp v into lo..hi. Python: `constrain`. Unlike `f64::clamp`, this does not panic when lo > hi (it
/// returns lo), which can happen for bounds on extreme parameter combinations.
pub fn constrain(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// A colour channel value: clamped to 0..255, then truncated to a whole number (as numpy's `astype(uint8)`
/// after `clip` does in the Python version).
fn to_channel(v: f64) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

/// `v`, or 1 if `v` is 0, to avoid dividing by zero. Python: `x or 1`.
fn nonzero(v: f64) -> f64 {
    if v == 0.0 { 1.0 } else { v }
}

/// Clip the segment [x1, y1, x2, y2] to `r`, or None if it lies entirely outside (Liang–Barsky).
/// Python: `clip_seg`.
pub fn clip_segment([x1, y1, x2, y2]: [f64; 4], r: Rect) -> Option<[f64; 4]> {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    // Each (p, q) pair is one edge: the segment is inside that edge where p * t <= q.
    for (p, q) in [(-dx, x1 - r.x0), (dx, r.x1 - x1), (-dy, y1 - r.y0), (dy, r.y1 - y1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None; // parallel to this edge and outside it
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return None;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return None;
            }
            t1 = t1.min(t);
        }
    }
    Some([x1 + t0 * dx, y1 + t0 * dy, x1 + t1 * dx, y1 + t1 * dy])
}

/// A box from `lo` to `hi` (1 inside, 0 outside) blurred with a Gaussian of sigma FEATHER / 2, evaluated
/// at `x`. This is exactly what Python gets by blurring the haze's mask with Skia's blur filter, computed
/// directly: the blur of a step edge is the Gaussian's cumulative distribution, written with `erf`.
fn blurred_box(x: f64, lo: f64, hi: f64) -> f64 {
    let k = (FEATHER / 2.0) * std::f64::consts::SQRT_2;
    (0.5 * (libm::erf((x - lo) / k) - libm::erf((x - hi) / k))).max(0.0)
}

/// Linear interpolation: a at t = 0, b at t = 1.
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// 0 below e0, 1 above e1, and a smooth S-curve in between.
pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = if e1 != e0 {
        constrain((x - e0) / (e1 - e0), 0.0, 1.0)
    } else if x >= e0 {
        1.0
    } else {
        0.0
    };
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_grid_fills_the_frame() {
        let r = Renderer::new(Params::default(), 42);
        // The last cell's right edge sits exactly on the border.
        let right = r.gx0 + (r.cols as f64 - 1.0) * r.pitch_x + r.cell;
        assert!((right - (W - r.p.border)).abs() < 1e-9);
        // The overlay anchor maps onto itself's fractional position in the grid.
        assert!((r.mx(ANCHOR) - (r.gx0 + AX * (right - r.gx0))).abs() < 1e-9);
    }

    #[test]
    fn corner_field_runs_from_calm_to_chaos() {
        let r = Renderer::new(Params::default(), 42);
        let (u0, v0) = r.field_uv(0, 0);
        let (u1, v1) = r.field_uv(r.cols - 1, r.rows - 1);
        assert_eq!((u0, v0, u1, v1), (0.0, 0.0, 1.0, 1.0));
        assert_eq!(r.chaos_core(u0, v0), 0.0);
        assert_eq!(r.chaos_core(u1, v1), 1.0);
        assert_eq!(r.geom_disorder(u1, v1), 1.0);
    }

    #[test]
    fn single_cell_grid_is_centred() {
        let p = Params { cols: 1, rows: 1, ..Params::default() };
        let r = Renderer::new(p, 1);
        assert!((r.gx0 + r.cell / 2.0 - W / 2.0).abs() < 1e-9);
        assert_eq!(r.field_uv(0, 0), (0.5, 0.5));
    }

    #[test]
    fn clip_segment_cases() {
        let r = Rect { x0: 0.0, y0: 0.0, x1: 10.0, y1: 10.0 };
        assert_eq!(clip_segment([2.0, 2.0, 8.0, 8.0], r), Some([2.0, 2.0, 8.0, 8.0])); // inside: unchanged
        assert_eq!(clip_segment([-5.0, 5.0, 15.0, 5.0], r), Some([0.0, 5.0, 10.0, 5.0])); // crosses: trimmed
        assert_eq!(clip_segment([-5.0, -5.0, -1.0, 20.0], r), None); // outside
    }

    #[test]
    fn blurred_box_fades_across_its_edges() {
        let (lo, hi) = (200.0, 1500.0);
        assert!(blurred_box(850.0, lo, hi) > 0.9999); // deep inside: kept
        assert!((blurred_box(lo, lo, hi) - 0.5).abs() < 1e-6); // on an edge: half
        assert!(blurred_box(lo - 3.0 * FEATHER, lo, hi) < 1e-4); // well outside: gone
        assert!(blurred_box(lo - 10.0, lo, hi) < blurred_box(lo + 10.0, lo, hi)); // rising inward
    }

    #[test]
    fn eleven_hero_strokes_at_default() {
        // The `heroes` parameter docs promise 11 strokes at heroes = 1.
        assert_eq!(HERO_STROKES.iter().map(|f| f.count).sum::<u32>(), 11);
    }

    #[test]
    fn smoothstep_shape() {
        assert_eq!(smoothstep(0.2, 0.6, 0.1), 0.0);
        // Halfway is 0.5, give or take floating-point rounding: (0.4 - 0.2) / (0.6 - 0.2) is not exact.
        assert!((smoothstep(0.2, 0.6, 0.4) - 0.5).abs() < 1e-12);
        assert_eq!(smoothstep(0.2, 0.6, 0.9), 1.0);
        assert_eq!(smoothstep(0.3, 0.3, 0.3), 1.0);
    }
}
