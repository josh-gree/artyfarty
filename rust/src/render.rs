//! The renderer (port of `lazurus/render.py`): a Schotter-inspired grid of concentric hand-drawn polygons
//! that thickens, distorts, gains colour and shatters into a polychrome nest, overlaid with sweeping
//! bristled marker strokes.
//!
//! So far: the geometry (grid layout, bounds, overlay mapping), the order→chaos field maths, and the
//! paper and film grain.

use std::f64::consts::PI;

use tiny_skia::Pixmap;

use crate::canvas::{rgba, Canvas};
use crate::noise::Noise;
use crate::params::{Color, Field, Params};
use crate::rng::{self, IndexedRandom, Rng, RngExt};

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
        let canvas = Canvas::new(pixmap, scale);
        // The haze, cells, nest, mid-field strokes and hero strokes are drawn here in later steps.
        let mut pixmap = canvas.into_pixmap();
        self.add_grain(&mut pixmap);
        pixmap
    }

    /// TEMPORARY check for step 7, removed once the real layers exist: a sheet of test strokes on paper.
    /// The same strokes are drawn by a Python script for comparison.
    pub fn render_stroke_sheet(&self, scale: f64) -> Pixmap {
        let gw = (W * scale).round() as u32;
        let gh = (H * scale).round() as u32;
        let mut pixmap = Pixmap::new(gw, gh).expect("image size must not be zero");
        self.paint_paper(&mut pixmap, scale);
        let mut canvas = Canvas::new(pixmap, scale);
        let mut rng = rng::stream(self.seed, 5);
        let (ink, pal) = (self.ink, self.palette);
        #[rustfmt::skip]
        let strokes = [
            // x1, y1, x2, y2, colour, width, alpha, taper
            (300.0, 300.0, 800.0, 300.0, ink, 7.8, 0.96, 0.16),     // calm ink lines
            (300.0, 380.0, 800.0, 380.0, ink, 9.0, 0.96, 0.30),
            (300.0, 460.0, 800.0, 470.0, ink, 11.0, 0.96, 0.45),
            (950.0, 300.0, 1450.0, 330.0, pal[0], 14.0, 0.96, 0.45), // medium coloured strokes
            (950.0, 420.0, 1450.0, 400.0, pal[3], 17.0, 0.96, 0.60),
            (950.0, 520.0, 1450.0, 560.0, pal[7], 20.0, 0.92, 0.62),
            (300.0, 700.0, 1400.0, 820.0, pal[10], 46.0, 0.90, 0.48), // big hero strokes
            (350.0, 1000.0, 1350.0, 900.0, pal[5], 40.0, 0.90, 0.48),
            (300.0, 1150.0, 1400.0, 1350.0, pal[2], 36.0, 0.90, 0.48),
            (1550.0, 300.0, 1520.0, 1400.0, ink, 9.0, 0.96, 0.30),  // a long vertical ink line
        ];
        for (x1, y1, x2, y2, col, w, alpha, taper) in strokes {
            self.marker(&mut canvas, &mut rng, (x1, y1), (x2, y2), col, w, alpha, taper);
        }
        let mut pixmap = canvas.into_pixmap();
        self.add_grain(&mut pixmap);
        pixmap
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
    fn smoothstep_shape() {
        assert_eq!(smoothstep(0.2, 0.6, 0.1), 0.0);
        // Halfway is 0.5, give or take floating-point rounding: (0.4 - 0.2) / (0.6 - 0.2) is not exact.
        assert!((smoothstep(0.2, 0.6, 0.4) - 0.5).abs() < 1e-12);
        assert_eq!(smoothstep(0.2, 0.6, 0.9), 1.0);
        assert_eq!(smoothstep(0.3, 0.3, 0.3), 1.0);
    }
}
