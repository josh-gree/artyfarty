//! Parameter space, palettes and colour helpers (port of `lazurus/params.py`).

use std::collections::HashMap;

/// An RGB colour, 0-255 per channel. Python: `tuple[int, int, int]`.
pub type Color = [u8; 3];

// ------------------------------------------------------------------ colour tables

// Each palette has 11 slots in a fixed semantic order:
// 0 red, 1 vermilion, 2 maroon, 3 deep blue, 4 light blue, 5 orange,
// 6 yellow, 7 green, 8 teal, 9 pink, 10 purple
pub const PALETTES: &[(&str, [Color; 11])] = &[
    ("marker", [[184, 46, 38], [200, 68, 42], [146, 34, 58], [52, 96, 178], [84, 138, 210], [218, 114, 44], [230, 186, 56], [114, 162, 62], [44, 140, 138], [208, 74, 142], [122, 64, 168]]),
    ("bauhaus", [[206, 40, 34], [222, 70, 30], [150, 28, 30], [24, 64, 160], [40, 110, 200], [232, 120, 20], [244, 196, 24], [30, 30, 30], [24, 64, 160], [206, 40, 34], [244, 196, 24]]),
    ("earth", [[170, 74, 48], [190, 104, 60], [112, 52, 40], [70, 90, 100], [118, 136, 132], [196, 132, 64], [208, 172, 92], [112, 124, 64], [78, 110, 92], [176, 104, 96], [110, 80, 96]]),
    ("ocean", [[60, 90, 150], [40, 120, 170], [20, 50, 100], [30, 80, 160], [110, 170, 220], [40, 150, 170], [160, 210, 210], [60, 150, 120], [20, 120, 130], [120, 110, 190], [70, 60, 140]]),
    ("neon", [[255, 40, 90], [255, 90, 40], [220, 20, 120], [40, 80, 255], [0, 190, 255], [255, 140, 0], [255, 230, 0], [60, 230, 90], [0, 220, 190], [255, 60, 200], [150, 60, 255]]),
    ("riso", [[255, 72, 110], [255, 108, 80], [200, 50, 110], [0, 120, 191], [90, 170, 230], [255, 128, 64], [255, 232, 0], [0, 169, 92], [0, 131, 138], [255, 72, 176], [118, 91, 167]]),
    ("pastel", [[232, 140, 140], [240, 168, 128], [200, 130, 160], [130, 160, 220], [160, 200, 236], [244, 190, 140], [244, 224, 150], [170, 210, 150], [140, 200, 196], [236, 160, 200], [180, 160, 220]]),
    ("sunset", [[220, 60, 50], [236, 96, 48], [160, 30, 60], [120, 50, 120], [200, 90, 140], [244, 140, 50], [250, 200, 80], [230, 120, 90], [180, 70, 100], [240, 110, 130], [100, 40, 110]]),
    ("forest", [[150, 60, 40], [180, 100, 50], [90, 40, 30], [40, 80, 70], [90, 130, 110], [190, 140, 60], [210, 190, 110], [70, 120, 50], [40, 100, 80], [150, 110, 80], [90, 90, 60]]),
];

pub const INKS: &[(&str, Color)] = &[
    ("black", [28, 30, 34]), ("navy", [22, 34, 78]), ("sepia", [72, 46, 30]), ("graphite", [78, 80, 86]),
    ("oxblood", [86, 20, 28]), ("forest", [20, 52, 36]), ("chalk", [232, 228, 214]),
];

pub const PAPERS: &[(&str, Color)] = &[
    ("cream", [234, 231, 218]), ("white", [245, 244, 240]), ("kraft", [204, 180, 144]), ("grey", [206, 206, 202]),
    ("blush", [238, 222, 214]), ("mint", [222, 234, 224]), ("night", [30, 32, 40]),
];

// The option lists for the three colour enums. They must list the same names, in the same order, as the
// tables above; the `option_lists_match_tables` test at the bottom checks that.
const PALETTE_NAMES: &[&str] = &["marker", "bauhaus", "earth", "ocean", "neon", "riso", "pastel", "sunset", "forest"];
const INK_NAMES: &[&str] = &["black", "navy", "sepia", "graphite", "oxblood", "forest", "chalk"];
const PAPER_NAMES: &[&str] = &["cream", "white", "kraft", "grey", "blush", "mint", "night"];

/// Look a name up in one of the (name, value) tables above. Python: `dict.get(name)`.
pub fn lookup<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

// ------------------------------------------------------------------ parameter table

/// What kind of value a parameter holds, with its default and allowed range or options.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A real number in `lo..=hi`.
    Num { default: f64, lo: f64, hi: f64 },
    /// A whole number in `lo..=hi` (stored as f64, like Python's ints get used in float maths).
    Int { default: f64, lo: f64, hi: f64 },
    /// One of a fixed list of names.
    Enum { default: &'static str, options: &'static [&'static str] },
}

/// One entry of the parameter space. Python: the `Param` dataclass.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub key: &'static str,
    pub group: &'static str,
    pub kind: Kind,
    pub desc: &'static str,
    /// Sampled after everything else (keeps older universe samples stable).
    pub late: bool,
}

// Small constructors so the table below reads like the Python one. `const fn` means they can run at
// compile time, which is what lets PARAM_SPACE be a constant.
const fn num(key: &'static str, group: &'static str, default: f64, lo: f64, hi: f64, desc: &'static str) -> Param {
    Param { key, group, kind: Kind::Num { default, lo, hi }, desc, late: false }
}
const fn int(key: &'static str, group: &'static str, default: f64, lo: f64, hi: f64, desc: &'static str) -> Param {
    Param { key, group, kind: Kind::Int { default, lo, hi }, desc, late: false }
}
const fn choice(key: &'static str, group: &'static str, default: &'static str, options: &'static [&'static str], desc: &'static str) -> Param {
    Param { key, group, kind: Kind::Enum { default, options }, desc, late: false }
}
impl Param {
    const fn late(self) -> Param {
        Param { late: true, ..self }
    }
}

// How the parameters fit together
// --------------------------------
// The image is a grid of cells inside a border. Each cell holds a few concentric hand-drawn polygons
// ("rings"). Moving across the grid the drawing goes from calm (thin, neat, mostly ink) to chaotic (thick,
// distorted, multicoloured, broken into shards). Three numbers, worked out per cell, drive almost
// everything:
//
// * `u`, `v`: how far the cell is along the order→chaos gradient, each 0..1. The `field` parameters
//   decide how they are computed from the cell's column and row.
// * geometric disorder (`gd`, 0..1): grows with `u` and `v`, times `disorder`. It controls how messy the
//   shapes are: position drift, rotation, corner jitter, line overshoot, dropped sides, extra shapes.
// * chaos core (0..1): `smoothstep(chaosStart, chaosEnd, u * v^1.35)`. It is only high where both `u`
//   and `v` are high. It controls colour (rings in the core are almost all coloured) and shattering.
//
// Sizes are authored for the original sketch's 141 px cells. The renderer scales lengths by
// `cell / 141` so the image looks the same at any grid size. "px" below means pixels in the full-size
// 1710x1696 image at that reference cell size.
//
// On top of the grid sit overlays (the shatter nest, mid-field strokes, hero strokes and haze). They were
// placed by hand in the original sketch and are mapped onto the current grid, mirrored toward the chaos
// focus.
pub const PARAM_SPACE: &[Param] = &[
    // ---------------------------------------------------------------- Grid
    // Number of cells across. The grid always spans the full width inside the border: cells stay square
    // and the gaps between them stretch, so `cols` and `rows` together set both the cell size and the gap
    // sizes. When a universe sample is drawn there is a 50% chance `rows` is forced to equal `cols`.
    int("cols", "Grid", 10.0, 4.0, 18.0, "Columns in the grid"),
    // Number of cells down. See `cols`.
    int("rows", "Grid", 10.0, 4.0, 18.0, "Rows in the grid"),
    // Cell size as a fraction of the distance from one cell to the next. Below 1 leaves a gutter between
    // cells; above 1 makes neighbouring cells overlap. The default 141/156 is the original sketch's
    // 141 px cells at a 156 px pitch.
    num("cellFill", "Grid", 141.0 / 156.0, 0.6, 1.15, "Cell size relative to pitch (gutter)"),
    // How many concentric polygons are drawn in each cell, outermost first, evenly spaced between the
    // cell edge and `innerSize`. Calm cells sometimes get one extra ring (always for the top three cells
    // of the first column). Rings too small to draw (under about 18 px) are skipped.
    int("rings", "Grid", 5.0, 2.0, 9.0, "Concentric rings per cell"),
    // Size of the innermost ring as a fraction of the cell. Small values give tightly nested rings that
    // shrink to a dot; large values give a few rings bunched near the edge with an empty middle.
    num("innerSize", "Grid", 33.0 / 141.0, 0.05, 0.6, "Size of innermost ring (fraction of cell)"),
    // Number of sides of each ring: 3 triangles, 4 squares (the classic look), up to 7. In disordered
    // cells the inner rings may lose a side (see `triangles`).
    int("sides", "Grid", 4.0, 3.0, 7.0, "Polygon sides of each ring"),
    // ---------------------------------------------------------------- Field
    // The shape of the order→chaos gradient, i.e. how each cell's `u` and `v` are computed:
    // * "corner": `u` follows the column and `v` the row, so chaos builds toward one corner (bottom-right
    //   by default). This is the original look.
    // * "radial": `u = v` = closeness to the focus point, so chaos is a blob around (focusX, focusY).
    // * "linear": `u = v` = position along the direction `fieldAngle`, so chaos is a band along one side.
    choice("field", "Field", "corner", &["corner", "radial", "linear"], "Shape of the order→chaos gradient"),
    // Horizontal position of the chaos focus across the grid, 0 = left column, 1 = right column. In
    // "corner" mode a value inside the grid folds the gradient so chaos peaks at that column and falls off
    // to both sides. It also chooses which side the overlays are mirrored to (right if >= 0.5).
    num("focusX", "Field", 1.0, 0.0, 1.0, "Horizontal position of the chaos focus"),
    // Vertical position of the chaos focus, 0 = top row, 1 = bottom row. Same rules as `focusX`.
    num("focusY", "Field", 1.0, 0.0, 1.0, "Vertical position of the chaos focus"),
    // Direction, in radians, in which chaos increases for the "linear" field: 0 = toward the right,
    // pi/2 = toward the bottom (y points down). Ignored by the other fields, except that in "linear" mode
    // it also decides where the overlays go.
    num("fieldAngle", "Field", 0.785, 0.0, 6.283, "Direction of a linear gradient (rad)"),
    // Overall multiplier on geometric disorder. Higher makes shapes go wobbly sooner and further from the
    // focus; lower keeps most of the grid neat. It does not change colour or shattering, which follow the
    // chaos core instead.
    num("disorder", "Field", 1.0, 0.2, 1.8, "Overall geometric disorder gain"),
    // Where the chaos core starts (in terms of `u * v^1.35`). Lower values let colour and shattering spread
    // further back toward the calm side.
    num("chaosStart", "Field", 0.28, 0.0, 0.7, "Where the polychrome phase transition starts"),
    // Where the chaos core reaches full strength. Close to `chaosStart` gives a sharp boundary between the
    // inked and multicoloured regions; far from it gives a long blend. Universe samples keep it at least
    // 0.05 above `chaosStart`.
    num("chaosEnd", "Field", 0.58, 0.1, 1.0, "Where the polychrome phase transition completes"),
    // ---------------------------------------------------------------- Geometry
    // How far cells and their rings slide away from their grid positions as disorder grows. A cell moves by
    // up to (2 + 28 * disorder * drift) px; each ring moves again by up to
    // disorder * (12..34) * drift px (inner rings more). 0 keeps everything centred.
    num("drift", "Geometry", 1.0, 0.0, 2.5, "Cell and ring position drift"),
    // How much rings twist as disorder grows. Calm rings get a barely visible tilt; fully disordered inner
    // rings can rotate by up to about one radian times this value.
    num("rotation", "Geometry", 1.0, 0.0, 2.5, "Ring rotation under disorder"),
    // Random offset of each polygon corner on its own, which makes squares into lopsided quadrilaterals.
    // Calm cells get about 1-2 px; disordered cells up to about 40 px, times this value.
    num("cornerJitter", "Geometry", 1.0, 0.0, 2.5, "Independent vertex jitter"),
    // How far each line runs past the corners it joins, the hand-drawn look of crossing ends. Calm cells:
    // -0.8..2.5 px (sometimes stopping short); disordered cells: 2 px up to about 25 px, times this value.
    num("overshoot", "Geometry", 1.0, 0.0, 3.0, "Line overshoot past corners"),
    // Chance that the inner rings of disordered cells drop one side (squares become triangles). Only
    // applies where disorder > 0.28; the chance is (disorder - 0.2) * 1.45 * this value. 0 turns it off.
    num("triangles", "Geometry", 1.0, 0.0, 3.0, "Emergence of reduced-side inner rings"),
    // In the chaos core (core > 0.52), the chance per ring that the ring is replaced by a "shard": two or
    // three edges of a broken triangle, scattered near the cell. The chance is core * 0.88 * this value.
    num("shatter", "Geometry", 1.0, 0.0, 1.6, "Rings breaking into shards in the chaos core"),
    // How many additional shards and small polygons get piled onto cells with disorder > 0.38, on top of
    // the rings. Roughly 0 to 7 per cell at 1; 0 turns them off.
    num("extras", "Geometry", 1.0, 0.0, 3.0, "Extra overlapping polygons in chaotic cells"),
    // ---------------------------------------------------------------- Stroke
    // Stroke width in px for the calmest cells. Width rises toward `weightMax` as the cell's progress
    // toward chaos grows. Both scale with the square root of the cell size. If a universe sample draws
    // `weightMin > weightMax` they are swapped.
    num("weightMin", "Stroke", 7.8, 2.0, 14.0, "Stroke weight in the calm region"),
    // Stroke width in px for the most chaotic cells. See `weightMin`.
    num("weightMax", "Stroke", 17.5, 6.0, 32.0, "Stroke weight in the chaotic region"),
    // How much strokes narrow toward their ends, like a marker lifting off the paper. 0 = even width all
    // along; 1 = the normal spindle shape; larger is more pointed (capped).
    num("taper", "Stroke", 1.0, 0.0, 1.5, "Spindle taper at stroke ends"),
    // Hand tremor. Each stroke bows slightly along its length and wavers with noise; this scales both.
    // 0 gives ruler-straight lines; 4 gives very shaky ones.
    num("wobble", "Stroke", 1.0, 0.0, 4.0, "Hand tremor / bowing of lines"),
    // Multiplier on the opacity of every stroke. Strokes are built from many overlapping translucent dabs,
    // so this sets how dense and saturated the ink looks: low is a dry, see-through marker, high is solid.
    num("opacity", "Stroke", 1.0, 0.35, 1.6, "Marker ink density"),
    // Strength of the bristle texture: lighter and darker lines and dots running along each stroke, like
    // the ribs left by a felt tip. 0 gives flat strokes.
    num("bristle", "Stroke", 1.0, 0.0, 3.0, "Bristle rib texture strength"),
    // How many small splatter dots are scattered just outside the edges of each stroke, per unit length.
    // 0 turns them off.
    num("specks", "Stroke", 1.0, 0.0, 5.0, "Splatter specks along strokes"),
    // ---------------------------------------------------------------- Colour
    // Which set of 11 colours the coloured rings and overlays use (see PALETTES). The slots always mean the
    // same thing (red, vermilion, maroon, ...), so each overlay stroke keeps its role in every palette.
    choice("palette", "Colour", "marker", PALETTE_NAMES, "Pigment set"),
    // Rotates the hue of every palette colour by this many degrees (ink and paper are not changed).
    // ±180 swaps colours for their opposites.
    num("hueShift", "Colour", 0.0, -180.0, 180.0, "Rotate palette hue (deg)"),
    // Multiplies the saturation of every palette colour. 0 makes the palette grey; above 1 makes it more
    // vivid (capped at full saturation). Ink and paper are not changed.
    num("saturation", "Colour", 1.0, 0.0, 1.5, "Palette saturation multiplier"),
    // How readily rings outside the chaos core are drawn in colour instead of ink. 0 leaves the ordered and
    // middle regions in ink (the chaos core itself stays coloured); 2 colours most rings.
    num("colorAmount", "Colour", 1.0, 0.0, 2.0, "How readily rings take colour vs ink"),
    // Chance that a calm cell (low `u`, `v` and disorder) gets a single coloured accent ring, either its
    // outer ring or its innermost ring (sometimes the two innermost). Cells near the top-left get warm
    // reds. The very first cell never gets one.
    num("calmAccent", "Colour", 0.54, 0.0, 1.0, "Chance a calm cell gets an accent ring"),
    // Colour of the structural lines that are not coloured (see INKS). "chalk" is a light ink meant for
    // the dark "night" paper; universe samples always pair the two.
    choice("ink", "Colour", "black", INK_NAMES, "Structural ink colour"),
    // Background paper tone (see PAPERS).
    choice("paper", "Colour", "cream", PAPER_NAMES, "Paper tone"),
    // ---------------------------------------------------------------- Overlay
    // Number of strokes in the shatter nest: a dense tangle of short, thick, mostly coloured strokes
    // scattered around the chaos focus, many crossed by a second stroke. 0 removes the nest.
    int("nest", "Overlay", 56.0, 0.0, 160.0, "Shatter-nest stroke count"),
    // How many of the four mid-field intruder strokes to draw (green, blue, pink, red, in that order).
    // These are medium strokes placed between the calm and chaotic regions, so colour reaches into the
    // middle of the grid.
    int("midStrokes", "Overlay", 4.0, 0.0, 4.0, "Mid-field intruder strokes"),
    // Multiplier on the number of hero strokes: the giant sweeping strokes across the chaos region, drawn
    // last so they sit on top. 1 gives 11 strokes, 0 none, 3 about 33.
    num("heroes", "Overlay", 1.0, 0.0, 3.0, "Giant sweeping hero strokes (multiplier)"),
    // Width multiplier for the hero strokes only.
    num("heroWidth", "Overlay", 1.0, 0.3, 2.0, "Hero stroke width"),
    // How far the overlays (nest, mid-field strokes, hero strokes, haze) spread out from the chaos focus.
    // Below 1 packs them into the corner; above 1 flings them further across the grid.
    num("spread", "Overlay", 1.0, 0.5, 1.6, "Spatial spread of the overlay explosion"),
    // ---------------------------------------------------------------- Surface
    // Multiplier on the number of translucent pastel triangles and circles washed behind the chaos region
    // (82 triangles and 34 circles at 1). They fade out softly before the border. 0 removes the haze.
    num("haze", "Surface", 1.0, 0.0, 3.0, "Translucent pastel haze facets"),
    // Strength of the large, soft, blotchy light and dark patches in the paper. 0 gives an even paper tone.
    num("mottle", "Surface", 1.0, 0.0, 4.0, "Paper mottling"),
    // Strength of the fine per-pixel noise added over the whole finished image, like film grain.
    // 0 turns it off.
    num("grain", "Surface", 1.0, 0.0, 4.0, "Final film grain"),
    // ---------------------------------------------------------------- Frame
    // Width of the empty margin around the grid on all four sides, in px at full size. A wider border
    // shrinks the grid. (Marked `late` so adding it did not change existing universe samples.)
    num("border", "Frame", 200.0, 140.0, 320.0, "Border width on all four sides (px at full size)").late(),
    // How far marks may spill out of the grid into the border, as a fraction of the border width. 0 keeps
    // every mark inside the grid area; 0.85 lets strokes run almost to the edge of the image. Strokes that
    // would cross the limit are shortened.
    num("bleed", "Frame", 0.5, 0.0, 0.85, "How far marks may push into the border (fraction of border)").late(),
];

/// Find a parameter's table entry by key.
pub fn find_param(key: &str) -> Option<&'static Param> {
    PARAM_SPACE.iter().find(|p| p.key == key)
}

// ------------------------------------------------------------------ parameter values

/// One parameter's current value. Python stores these in a `dict[str, Any]`; Rust needs to know the type,
/// so a value is either a number or a piece of text.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Text(String),
}

/// A full set of parameter values: every key in PARAM_SPACE has exactly one value.
#[derive(Debug, Clone)]
pub struct Params {
    values: HashMap<&'static str, Value>,
}

impl Params {
    /// All parameters at their defaults. Python: `DEFAULT_PARAMS` / `resolve_params({})`.
    pub fn defaults() -> Params {
        let mut values = HashMap::new();
        for p in PARAM_SPACE {
            let v = match p.kind {
                Kind::Num { default, .. } | Kind::Int { default, .. } => Value::Num(default),
                Kind::Enum { default, .. } => Value::Text(default.to_string()),
            };
            values.insert(p.key, v);
        }
        Params { values }
    }

    /// Set one parameter, rejecting unknown keys and values of the wrong type.
    /// Python: the unknown-key check in `resolve_params`.
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), String> {
        let param = find_param(key).ok_or_else(|| format!("unknown parameter: {key}"))?;
        let type_ok = matches!(
            (&param.kind, &value),
            (Kind::Num { .. } | Kind::Int { .. }, Value::Num(_)) | (Kind::Enum { .. }, Value::Text(_))
        );
        if !type_ok {
            return Err(format!("parameter {key} cannot be set to {value:?}"));
        }
        self.values.insert(param.key, value);
        Ok(())
    }

    /// A numeric parameter. Python: `P["key"]`.
    pub fn num(&self, key: &str) -> f64 {
        match self.values.get(key) {
            Some(Value::Num(v)) => *v,
            other => panic!("parameter {key} is not a number: {other:?}"),
        }
    }

    /// A numeric parameter truncated to a whole number. Python: `int(P["key"])`.
    pub fn int(&self, key: &str) -> i64 {
        self.num(key) as i64
    }

    /// A text parameter. Python: `P["key"]` for the enum keys.
    pub fn text(&self, key: &str) -> &str {
        match self.values.get(key) {
            Some(Value::Text(s)) => s,
            other => panic!("parameter {key} is not text: {other:?}"),
        }
    }
}

// ------------------------------------------------------------------ palette building

/// The palette with hue shift and saturation applied. Python: `build_palette`.
pub fn build_palette(p: &Params) -> [Color; 11] {
    let base = lookup(PALETTES, p.text("palette")).unwrap_or(PALETTES[0].1);
    let (shift, sat) = (p.num("hueShift"), p.num("saturation"));
    if shift == 0.0 && sat == 1.0 {
        return base;
    }
    base.map(|[r, g, b]| {
        let (h, l, s) = rgb_to_hls(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        let h = (h + shift / 360.0).rem_euclid(1.0);
        let s = (s * sat).min(1.0);
        let (r, g, b) = hls_to_rgb(h, l, s);
        [to_byte(r), to_byte(g), to_byte(b)]
    })
}

fn to_byte(c: f64) -> u8 {
    (c * 255.0).round() as u8
}

// The two functions below are line-for-line ports of Python's `colorsys.rgb_to_hls` / `hls_to_rgb`.
// All channels are 0..1. Python's `x % 1.0` is always >= 0; Rust's `%` keeps the sign, so `rem_euclid` is
// used where Python uses `%`.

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

    #[test]
    fn option_lists_match_tables() {
        fn names<T>(t: &[(&'static str, T)]) -> Vec<&'static str> {
            t.iter().map(|(n, _)| *n).collect()
        }
        assert_eq!(names(PALETTES), PALETTE_NAMES);
        assert_eq!(names(INKS), INK_NAMES);
        assert_eq!(names(PAPERS), PAPER_NAMES);
    }

    #[test]
    fn table_shape_matches_python() {
        assert_eq!(PARAM_SPACE.len(), 44);
        assert_eq!(PARAM_SPACE.iter().filter(|p| p.late).count(), 2);
    }

    #[test]
    fn hue_shift_matches_python() {
        let mut p = Params::defaults();
        p.set("palette", Value::Text("riso".into())).unwrap();
        p.set("hueShift", Value::Num(40.0)).unwrap();
        p.set("saturation", Value::Num(0.6)).unwrap();
        // From Python: build_palette(resolve_params({'hueShift':40,'saturation':0.6,'palette':'riso'}))
        let expected: [Color; 11] = [[218, 159, 109], [220, 202, 115], [170, 104, 80], [43, 38, 153], [126, 118, 202],
            [217, 217, 102], [116, 204, 51], [34, 114, 135], [28, 51, 110], [218, 119, 109], [152, 106, 151]];
        assert_eq!(build_palette(&p), expected);
    }

    #[test]
    fn set_rejects_bad_input() {
        let mut p = Params::defaults();
        assert!(p.set("nope", Value::Num(1.0)).is_err());
        assert!(p.set("cols", Value::Text("ten".into())).is_err());
    }
}
