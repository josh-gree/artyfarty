//! The renderer (port of `lazurus/render.py`): a Schotter-inspired grid of concentric hand-drawn polygons
//! that thickens, distorts, gains colour and shatters into a polychrome nest, overlaid with sweeping
//! bristled marker strokes.
//!
//! So far: the geometry (grid layout, bounds, overlay mapping) and the order→chaos field maths.

use crate::noise::Noise;
use crate::params::{Color, Field, Params};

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
    fn smoothstep_shape() {
        assert_eq!(smoothstep(0.2, 0.6, 0.1), 0.0);
        // Halfway is 0.5, give or take floating-point rounding: (0.4 - 0.2) / (0.6 - 0.2) is not exact.
        assert!((smoothstep(0.2, 0.6, 0.4) - 0.5).abs() < 1e-12);
        assert_eq!(smoothstep(0.2, 0.6, 0.9), 1.0);
        assert_eq!(smoothstep(0.3, 0.3, 0.3), 1.0);
    }
}
