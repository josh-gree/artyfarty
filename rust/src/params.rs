//! Parameters, palettes and colours (port of `lazurus/params.py`).
//!
//! `Params` is a plain struct with one typed field per parameter. serde turns it to and from JSON: missing
//! keys take their default, unknown keys and wrong types are errors. `PARAM_SPACE` lists the range or
//! options of each parameter, which the universe sampler and the sweep need.

use serde::{Deserialize, Serialize};

/// An RGB colour, 0-255 per channel. Python: `tuple[int, int, int]`.
pub type Color = [u8; 3];

/// A JSON object: parameter key → value.
pub type JsonMap = serde_json::Map<String, serde_json::Value>;

// ------------------------------------------------------------------ parameters

/// One complete set of parameters.
///
/// How the parameters fit together
/// -------------------------------
/// The image is a grid of cells inside a border. Each cell holds a few concentric hand-drawn polygons
/// ("rings"). Moving across the grid the drawing goes from calm (thin, neat, mostly ink) to chaotic (thick,
/// distorted, multicoloured, broken into shards). Three numbers, worked out per cell, drive almost
/// everything:
///
/// * `u`, `v`: how far the cell is along the order→chaos gradient, each 0..1. The field parameters
///   decide how they are computed from the cell's column and row.
/// * geometric disorder (`gd`, 0..1): grows with `u` and `v`, times `disorder`. It controls how messy the
///   shapes are: position drift, rotation, corner jitter, line overshoot, dropped sides, extra shapes.
/// * chaos core (0..1): `smoothstep(chaos_start, chaos_end, u * v^1.35)`. It is only high where both `u`
///   and `v` are high. It controls colour (rings in the core are almost all coloured) and shattering.
///
/// Sizes are authored for the original sketch's 141 px cells. The renderer scales lengths by
/// `cell / 141` so the image looks the same at any grid size. "px" below means pixels in the full-size
/// 1710x1696 image at that reference cell size.
///
/// On top of the grid sit overlays (the shatter nest, mid-field strokes, hero strokes and haze). They were
/// placed by hand in the original sketch and are mapped onto the current grid, mirrored toward the chaos
/// focus.
///
/// In JSON the keys are camelCase, as in the Python version (`cellFill`, `focusX`, ...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Params {
    // ---------------------------------------------------------------- Grid
    /// Number of cells across. The grid always spans the full width inside the border: cells stay square
    /// and the gaps between them stretch, so `cols` and `rows` together set both the cell size and the gap
    /// sizes. When a universe sample is drawn there is a 50% chance `rows` is forced to equal `cols`.
    pub cols: u32,
    /// Number of cells down. See `cols`.
    pub rows: u32,
    /// Cell size as a fraction of the distance from one cell to the next. Below 1 leaves a gutter between
    /// cells; above 1 makes neighbouring cells overlap. The default 141/156 is the original sketch's
    /// 141 px cells at a 156 px pitch.
    pub cell_fill: f64,
    /// How many concentric polygons are drawn in each cell, outermost first, evenly spaced between the
    /// cell edge and `inner_size`. Calm cells sometimes get one extra ring (always for the top three cells
    /// of the first column). Rings too small to draw (under about 18 px) are skipped.
    pub rings: u32,
    /// Size of the innermost ring as a fraction of the cell. Small values give tightly nested rings that
    /// shrink to a dot; large values give a few rings bunched near the edge with an empty middle.
    pub inner_size: f64,
    /// Number of sides of each ring: 3 triangles, 4 squares (the classic look), up to 7. In disordered
    /// cells the inner rings may lose a side (see `triangles`).
    pub sides: u32,

    // ---------------------------------------------------------------- Field
    /// The shape of the order→chaos gradient, i.e. how each cell's `u` and `v` are computed. See
    /// [`Field`].
    pub field: Field,
    /// Horizontal position of the chaos focus across the grid, 0 = left column, 1 = right column. In
    /// "corner" mode a value inside the grid folds the gradient so chaos peaks at that column and falls off
    /// to both sides. It also chooses which side the overlays are mirrored to (right if >= 0.5).
    pub focus_x: f64,
    /// Vertical position of the chaos focus, 0 = top row, 1 = bottom row. Same rules as `focus_x`.
    pub focus_y: f64,
    /// Direction, in radians, in which chaos increases for the "linear" field: 0 = toward the right,
    /// pi/2 = toward the bottom (y points down). Ignored by the other fields, except that in "linear" mode
    /// it also decides where the overlays go.
    pub field_angle: f64,
    /// Overall multiplier on geometric disorder. Higher makes shapes go wobbly sooner and further from the
    /// focus; lower keeps most of the grid neat. It does not change colour or shattering, which follow the
    /// chaos core instead.
    pub disorder: f64,
    /// Where the chaos core starts (in terms of `u * v^1.35`). Lower values let colour and shattering spread
    /// further back toward the calm side.
    pub chaos_start: f64,
    /// Where the chaos core reaches full strength. Close to `chaos_start` gives a sharp boundary between
    /// the inked and multicoloured regions; far from it gives a long blend. Universe samples keep it at
    /// least 0.05 above `chaos_start`.
    pub chaos_end: f64,

    // ---------------------------------------------------------------- Geometry
    /// How far cells and their rings slide away from their grid positions as disorder grows. A cell moves
    /// by up to (2 + 28 * disorder * drift) px; each ring moves again by up to disorder * (12..34) * drift
    /// px (inner rings more). 0 keeps everything centred.
    pub drift: f64,
    /// How much rings twist as disorder grows. Calm rings get a barely visible tilt; fully disordered inner
    /// rings can rotate by up to about one radian times this value.
    pub rotation: f64,
    /// Random offset of each polygon corner on its own, which makes squares into lopsided quadrilaterals.
    /// Calm cells get about 1-2 px; disordered cells up to about 40 px, times this value.
    pub corner_jitter: f64,
    /// How far each line runs past the corners it joins, the hand-drawn look of crossing ends. Calm cells:
    /// -0.8..2.5 px (sometimes stopping short); disordered cells: 2 px up to about 25 px, times this value.
    pub overshoot: f64,
    /// Chance that the inner rings of disordered cells drop one side (squares become triangles). Only
    /// applies where disorder > 0.28; the chance is (disorder - 0.2) * 1.45 * this value. 0 turns it off.
    pub triangles: f64,
    /// In the chaos core (core > 0.52), the chance per ring that the ring is replaced by a "shard": two or
    /// three edges of a broken triangle, scattered near the cell. The chance is core * 0.88 * this value.
    pub shatter: f64,
    /// How many additional shards and small polygons get piled onto cells with disorder > 0.38, on top of
    /// the rings. Roughly 0 to 7 per cell at 1; 0 turns them off.
    pub extras: f64,

    // ---------------------------------------------------------------- Stroke
    /// Stroke width in px for the calmest cells. Width rises toward `weight_max` as the cell's progress
    /// toward chaos grows. Both scale with the square root of the cell size. If a universe sample draws
    /// `weight_min > weight_max` they are swapped.
    pub weight_min: f64,
    /// Stroke width in px for the most chaotic cells. See `weight_min`.
    pub weight_max: f64,
    /// How much strokes narrow toward their ends, like a marker lifting off the paper. 0 = even width all
    /// along; 1 = the normal spindle shape; larger is more pointed (capped).
    pub taper: f64,
    /// Hand tremor. Each stroke bows slightly along its length and wavers with noise; this scales both.
    /// 0 gives ruler-straight lines; 4 gives very shaky ones.
    pub wobble: f64,
    /// Multiplier on the opacity of every stroke. Strokes are built from many overlapping translucent dabs,
    /// so this sets how dense and saturated the ink looks: low is a dry, see-through marker, high is solid.
    pub opacity: f64,
    /// Strength of the bristle texture: lighter and darker lines and dots running along each stroke, like
    /// the ribs left by a felt tip. 0 gives flat strokes.
    pub bristle: f64,
    /// How many small splatter dots are scattered just outside the edges of each stroke, per unit length.
    /// 0 turns them off.
    pub specks: f64,

    // ---------------------------------------------------------------- Colour
    /// Which set of 11 colours the coloured rings and overlays use. The slots always mean the same thing
    /// (red, vermilion, maroon, ...), so each overlay stroke keeps its role in every palette.
    pub palette: Palette,
    /// Rotates the hue of every palette colour by this many degrees (ink and paper are not changed).
    /// ±180 swaps colours for their opposites.
    pub hue_shift: f64,
    /// Multiplies the saturation of every palette colour. 0 makes the palette grey; above 1 makes it more
    /// vivid (capped at full saturation). Ink and paper are not changed.
    pub saturation: f64,
    /// How readily rings outside the chaos core are drawn in colour instead of ink. 0 leaves the ordered and
    /// middle regions in ink (the chaos core itself stays coloured); 2 colours most rings.
    pub color_amount: f64,
    /// Chance that a calm cell (low `u`, `v` and disorder) gets a single coloured accent ring, either its
    /// outer ring or its innermost ring (sometimes the two innermost). Cells near the top-left get warm
    /// reds. The very first cell never gets one.
    pub calm_accent: f64,
    /// Colour of the structural lines that are not coloured. `Chalk` is a light ink meant for the dark
    /// `Night` paper; universe samples always pair the two.
    pub ink: Ink,
    /// Background paper tone.
    pub paper: Paper,

    // ---------------------------------------------------------------- Overlay
    /// Number of strokes in the shatter nest: a dense tangle of short, thick, mostly coloured strokes
    /// scattered around the chaos focus, many crossed by a second stroke. 0 removes the nest.
    pub nest: u32,
    /// How many of the four mid-field intruder strokes to draw (green, blue, pink, red, in that order).
    /// These are medium strokes placed between the calm and chaotic regions, so colour reaches into the
    /// middle of the grid.
    pub mid_strokes: u32,
    /// Multiplier on the number of hero strokes: the giant sweeping strokes across the chaos region, drawn
    /// last so they sit on top. 1 gives 11 strokes, 0 none, 3 about 33.
    pub heroes: f64,
    /// Width multiplier for the hero strokes only.
    pub hero_width: f64,
    /// How far the overlays (nest, mid-field strokes, hero strokes, haze) spread out from the chaos focus.
    /// Below 1 packs them into the corner; above 1 flings them further across the grid.
    pub spread: f64,

    // ---------------------------------------------------------------- Surface
    /// Multiplier on the number of translucent pastel triangles and circles washed behind the chaos region
    /// (82 triangles and 34 circles at 1). They fade out softly before the border. 0 removes the haze.
    pub haze: f64,
    /// Strength of the large, soft, blotchy light and dark patches in the paper. 0 gives an even paper
    /// tone.
    pub mottle: f64,
    /// Strength of the fine per-pixel noise added over the whole finished image, like film grain.
    /// 0 turns it off.
    pub grain: f64,

    // ---------------------------------------------------------------- Frame
    /// Width of the empty margin around the grid on all four sides, in px at full size. A wider border
    /// shrinks the grid.
    pub border: f64,
    /// How far marks may spill out of the grid into the border, as a fraction of the border width. 0 keeps
    /// every mark inside the grid area; 0.85 lets strokes run almost to the edge of the image. Strokes that
    /// would cross the limit are shortened.
    pub bleed: f64,
}

impl Default for Params {
    fn default() -> Params {
        Params {
            cols: 10,
            rows: 10,
            cell_fill: 141.0 / 156.0,
            rings: 5,
            inner_size: 33.0 / 141.0,
            sides: 4,
            field: Field::Corner,
            focus_x: 1.0,
            focus_y: 1.0,
            field_angle: 0.785,
            disorder: 1.0,
            chaos_start: 0.28,
            chaos_end: 0.58,
            drift: 1.0,
            rotation: 1.0,
            corner_jitter: 1.0,
            overshoot: 1.0,
            triangles: 1.0,
            shatter: 1.0,
            extras: 1.0,
            weight_min: 7.8,
            weight_max: 17.5,
            taper: 1.0,
            wobble: 1.0,
            opacity: 1.0,
            bristle: 1.0,
            specks: 1.0,
            palette: Palette::Marker,
            hue_shift: 0.0,
            saturation: 1.0,
            color_amount: 1.0,
            calm_accent: 0.54,
            ink: Ink::Black,
            paper: Paper::Cream,
            nest: 56,
            mid_strokes: 4,
            heroes: 1.0,
            hero_width: 1.0,
            spread: 1.0,
            haze: 1.0,
            mottle: 1.0,
            grain: 1.0,
            border: 200.0,
            bleed: 0.5,
        }
    }
}

impl Params {
    /// These parameters with a JSON object of overrides applied, e.g. `{"cols": 14, "palette": "riso"}`.
    /// Unknown keys and values of the wrong type are errors. Python: `resolve_params`.
    pub fn with_overrides(&self, json: &str) -> Result<Params, serde_json::Error> {
        self.with_override_map(serde_json::from_str(json)?)
    }

    /// Same as `with_overrides`, for overrides that are already a JSON object in memory.
    pub fn with_override_map(&self, overrides: JsonMap) -> Result<Params, serde_json::Error> {
        let mut merged = serde_json::to_value(self)?;
        merged.as_object_mut().expect("Params serializes to a JSON object").extend(overrides);
        serde_json::from_value(merged)
    }

    /// The palette with hue shift and saturation applied. Python: `build_palette`.
    pub fn palette_colors(&self) -> [Color; 11] {
        let base = self.palette.colors();
        if self.hue_shift == 0.0 && self.saturation == 1.0 {
            return base;
        }
        base.map(|[r, g, b]| {
            let (h, l, s) = rgb_to_hls(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
            let h = (h + self.hue_shift / 360.0).rem_euclid(1.0);
            let s = (s * self.saturation).min(1.0);
            let (r, g, b) = hls_to_rgb(h, l, s);
            [to_byte(r), to_byte(g), to_byte(b)]
        })
    }
}

// ------------------------------------------------------------------ choices

/// The shape of the order→chaos gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    /// `u` follows the column and `v` the row, so chaos builds toward one corner (bottom-right by default).
    /// This is the original look.
    Corner,
    /// `u = v` = closeness to the focus point, so chaos is a blob around (focus_x, focus_y).
    Radial,
    /// `u = v` = position along the direction `field_angle`, so chaos is a band along one side.
    Linear,
}

/// Pigment sets. Each has 11 slots in a fixed order: 0 red, 1 vermilion, 2 maroon, 3 deep blue,
/// 4 light blue, 5 orange, 6 yellow, 7 green, 8 teal, 9 pink, 10 purple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Palette { Marker, Bauhaus, Earth, Ocean, Neon, Riso, Pastel, Sunset, Forest }

impl Palette {
    pub fn colors(self) -> [Color; 11] {
        match self {
            Palette::Marker => [[184, 46, 38], [200, 68, 42], [146, 34, 58], [52, 96, 178], [84, 138, 210], [218, 114, 44], [230, 186, 56], [114, 162, 62], [44, 140, 138], [208, 74, 142], [122, 64, 168]],
            Palette::Bauhaus => [[206, 40, 34], [222, 70, 30], [150, 28, 30], [24, 64, 160], [40, 110, 200], [232, 120, 20], [244, 196, 24], [30, 30, 30], [24, 64, 160], [206, 40, 34], [244, 196, 24]],
            Palette::Earth => [[170, 74, 48], [190, 104, 60], [112, 52, 40], [70, 90, 100], [118, 136, 132], [196, 132, 64], [208, 172, 92], [112, 124, 64], [78, 110, 92], [176, 104, 96], [110, 80, 96]],
            Palette::Ocean => [[60, 90, 150], [40, 120, 170], [20, 50, 100], [30, 80, 160], [110, 170, 220], [40, 150, 170], [160, 210, 210], [60, 150, 120], [20, 120, 130], [120, 110, 190], [70, 60, 140]],
            Palette::Neon => [[255, 40, 90], [255, 90, 40], [220, 20, 120], [40, 80, 255], [0, 190, 255], [255, 140, 0], [255, 230, 0], [60, 230, 90], [0, 220, 190], [255, 60, 200], [150, 60, 255]],
            Palette::Riso => [[255, 72, 110], [255, 108, 80], [200, 50, 110], [0, 120, 191], [90, 170, 230], [255, 128, 64], [255, 232, 0], [0, 169, 92], [0, 131, 138], [255, 72, 176], [118, 91, 167]],
            Palette::Pastel => [[232, 140, 140], [240, 168, 128], [200, 130, 160], [130, 160, 220], [160, 200, 236], [244, 190, 140], [244, 224, 150], [170, 210, 150], [140, 200, 196], [236, 160, 200], [180, 160, 220]],
            Palette::Sunset => [[220, 60, 50], [236, 96, 48], [160, 30, 60], [120, 50, 120], [200, 90, 140], [244, 140, 50], [250, 200, 80], [230, 120, 90], [180, 70, 100], [240, 110, 130], [100, 40, 110]],
            Palette::Forest => [[150, 60, 40], [180, 100, 50], [90, 40, 30], [40, 80, 70], [90, 130, 110], [190, 140, 60], [210, 190, 110], [70, 120, 50], [40, 100, 80], [150, 110, 80], [90, 90, 60]],
        }
    }
}

/// Structural ink colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ink { Black, Navy, Sepia, Graphite, Oxblood, Forest, Chalk }

impl Ink {
    pub fn color(self) -> Color {
        match self {
            Ink::Black => [28, 30, 34],
            Ink::Navy => [22, 34, 78],
            Ink::Sepia => [72, 46, 30],
            Ink::Graphite => [78, 80, 86],
            Ink::Oxblood => [86, 20, 28],
            Ink::Forest => [20, 52, 36],
            Ink::Chalk => [232, 228, 214],
        }
    }
}

/// Paper tones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper { Cream, White, Kraft, Grey, Blush, Mint, Night }

impl Paper {
    pub fn color(self) -> Color {
        match self {
            Paper::Cream => [234, 231, 218],
            Paper::White => [245, 244, 240],
            Paper::Kraft => [204, 180, 144],
            Paper::Grey => [206, 206, 202],
            Paper::Blush => [238, 222, 214],
            Paper::Mint => [222, 234, 224],
            Paper::Night => [30, 32, 40],
        }
    }
}

// ------------------------------------------------------------------ parameter space

/// The range a parameter is sampled from by the universe sampler and the sweep.
#[derive(Debug, Clone, Copy)]
pub enum Range {
    Num(f64, f64),
    Int(u32, u32),
    Choice(&'static [&'static str]),
}

/// One parameter's entry in the parameter space. Python: the `Param` dataclass (the default and the
/// description now live on the `Params` struct).
#[derive(Debug, Clone, Copy)]
pub struct Param {
    /// The JSON key, as in `Params`' JSON form.
    pub key: &'static str,
    pub group: &'static str,
    pub range: Range,
    /// Sampled after everything else, so adding it did not change older universe samples.
    pub late: bool,
}

const fn p(key: &'static str, group: &'static str, range: Range) -> Param {
    Param { key, group, range, late: false }
}

use Range::{Choice, Int, Num};

/// The sampling range of every parameter, in the Python order (which the universe sampler follows).
pub const PARAM_SPACE: &[Param] = &[
    p("cols", "Grid", Int(4, 18)),
    p("rows", "Grid", Int(4, 18)),
    p("cellFill", "Grid", Num(0.6, 1.15)),
    p("rings", "Grid", Int(2, 9)),
    p("innerSize", "Grid", Num(0.05, 0.6)),
    p("sides", "Grid", Int(3, 7)),
    p("field", "Field", Choice(&["corner", "radial", "linear"])),
    p("focusX", "Field", Num(0.0, 1.0)),
    p("focusY", "Field", Num(0.0, 1.0)),
    p("fieldAngle", "Field", Num(0.0, 6.283)),
    p("disorder", "Field", Num(0.2, 1.8)),
    p("chaosStart", "Field", Num(0.0, 0.7)),
    p("chaosEnd", "Field", Num(0.1, 1.0)),
    p("drift", "Geometry", Num(0.0, 2.5)),
    p("rotation", "Geometry", Num(0.0, 2.5)),
    p("cornerJitter", "Geometry", Num(0.0, 2.5)),
    p("overshoot", "Geometry", Num(0.0, 3.0)),
    p("triangles", "Geometry", Num(0.0, 3.0)),
    p("shatter", "Geometry", Num(0.0, 1.6)),
    p("extras", "Geometry", Num(0.0, 3.0)),
    p("weightMin", "Stroke", Num(2.0, 14.0)),
    p("weightMax", "Stroke", Num(6.0, 32.0)),
    p("taper", "Stroke", Num(0.0, 1.5)),
    p("wobble", "Stroke", Num(0.0, 4.0)),
    p("opacity", "Stroke", Num(0.35, 1.6)),
    p("bristle", "Stroke", Num(0.0, 3.0)),
    p("specks", "Stroke", Num(0.0, 5.0)),
    p("palette", "Colour", Choice(&["marker", "bauhaus", "earth", "ocean", "neon", "riso", "pastel", "sunset", "forest"])),
    p("hueShift", "Colour", Num(-180.0, 180.0)),
    p("saturation", "Colour", Num(0.0, 1.5)),
    p("colorAmount", "Colour", Num(0.0, 2.0)),
    p("calmAccent", "Colour", Num(0.0, 1.0)),
    p("ink", "Colour", Choice(&["black", "navy", "sepia", "graphite", "oxblood", "forest", "chalk"])),
    p("paper", "Colour", Choice(&["cream", "white", "kraft", "grey", "blush", "mint", "night"])),
    p("nest", "Overlay", Int(0, 160)),
    p("midStrokes", "Overlay", Int(0, 4)),
    p("heroes", "Overlay", Num(0.0, 3.0)),
    p("heroWidth", "Overlay", Num(0.3, 2.0)),
    p("spread", "Overlay", Num(0.5, 1.6)),
    p("haze", "Surface", Num(0.0, 3.0)),
    p("mottle", "Surface", Num(0.0, 4.0)),
    p("grain", "Surface", Num(0.0, 4.0)),
    Param { late: true, ..p("border", "Frame", Num(140.0, 320.0)) },
    Param { late: true, ..p("bleed", "Frame", Num(0.0, 0.85)) },
];

// ------------------------------------------------------------------ colour conversion

fn to_byte(c: f64) -> u8 {
    (c * 255.0).round() as u8
}

// Line-for-line ports of Python's `colorsys.rgb_to_hls` / `hls_to_rgb`. All channels are 0..1. Python's
// `x % 1.0` is always >= 0; Rust's `%` keeps the sign, so `rem_euclid` is used where Python uses `%`.

fn rgb_to_hls(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let sumc = maxc + minc;
    let rangec = maxc - minc;
    let l = sumc / 2.0;
    if minc == maxc {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 { rangec / sumc } else { rangec / (2.0 - maxc - minc) };
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    ((h / 6.0).rem_euclid(1.0), l, s)
}

fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let m1 = 2.0 * l - m2;
    (hue_v(m1, m2, h + 1.0 / 3.0), hue_v(m1, m2, h), hue_v(m1, m2, h - 1.0 / 3.0))
}

fn hue_v(m1: f64, m2: f64, hue: f64) -> f64 {
    let hue = hue.rem_euclid(1.0);
    if hue < 1.0 / 6.0 {
        m1 + (m2 - m1) * hue * 6.0
    } else if hue < 0.5 {
        m2
    } else if hue < 2.0 / 3.0 {
        m1 + (m2 - m1) * (2.0 / 3.0 - hue) * 6.0
    } else {
        m1
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    /// PARAM_SPACE and the Params struct must list the same keys, in the same order.
    #[test]
    fn param_space_matches_struct() {
        let json = serde_json::to_value(Params::default()).unwrap();
        let struct_keys: Vec<&str> = json.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        let table_keys: Vec<&str> = PARAM_SPACE.iter().map(|p| p.key).collect();
        let mut sorted = table_keys.clone();
        sorted.sort();
        assert_eq!(struct_keys, sorted); // serde_json's map is sorted by key
        assert_eq!(table_keys.len(), 44);
        assert_eq!(PARAM_SPACE.iter().filter(|p| p.late).count(), 2);
    }

    /// Every option in PARAM_SPACE must be accepted by the matching enum.
    #[test]
    fn choices_are_valid() {
        for param in PARAM_SPACE {
            if let Range::Choice(options) = param.range {
                for option in options {
                    let json = format!(r#"{{"{}": "{}"}}"#, param.key, option);
                    assert!(Params::default().with_overrides(&json).is_ok(), "{json} rejected");
                }
            }
        }
    }

    #[test]
    fn overrides() {
        let p = Params::default().with_overrides(r#"{"cols": 14, "palette": "riso"}"#).unwrap();
        assert_eq!((p.cols, p.palette, p.rows), (14, Palette::Riso, 10));
        assert!(Params::default().with_overrides(r#"{"nope": 1}"#).is_err());
        assert!(Params::default().with_overrides(r#"{"cols": "ten"}"#).is_err());
        assert!(Params::default().with_overrides(r#"{"palette": "mauve"}"#).is_err());
    }

    #[test]
    fn hue_shift_matches_python() {
        let p = Params::default()
            .with_overrides(r#"{"palette": "riso", "hueShift": 40, "saturation": 0.6}"#)
            .unwrap();
        // From Python: build_palette(resolve_params({'hueShift':40,'saturation':0.6,'palette':'riso'}))
        let expected: [Color; 11] = [[218, 159, 109], [220, 202, 115], [170, 104, 80], [43, 38, 153], [126, 118, 202],
            [217, 217, 102], [116, 204, 51], [34, 114, 135], [28, 51, 110], [218, 119, 109], [152, 106, 151]];
        assert_eq!(p.palette_colors(), expected);
    }
}
