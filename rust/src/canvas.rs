//! The two drawing primitives the renderer uses, on top of tiny-skia: filled circles and stroked
//! polylines, in translucent colours. Python: the skia `canvas.drawCircle` / `canvas.drawPath` calls.
//!
//! All coordinates are in full-size image px (1710x1696). The canvas scales them to the output size,
//! like Python's `canvas.scale(scale, scale)`.

use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// A colour with opacity, as the canvas draws it.
#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Build a colour from float channels and an opacity in 0..1. Channels are clamped to 0..255 and
/// truncated; opacity is rounded. Python: `_argb`.
pub fn rgba(r: f64, g: f64, b: f64, a: f64) -> Rgba {
    let channel = |v: f64| v.clamp(0.0, 255.0) as u8;
    let a = if a >= 1.0 { 255 } else { (a.max(0.0) * 255.0 + 0.5) as u8 };
    Rgba { r: channel(r), g: channel(g), b: channel(b), a }
}

pub struct Canvas {
    pixmap: Pixmap,
    transform: Transform,
}

impl Canvas {
    /// Draw onto `pixmap`, with full-size coordinates scaled by `scale`.
    pub fn new(pixmap: Pixmap, scale: f64) -> Canvas {
        Canvas { pixmap, transform: Transform::from_scale(scale as f32, scale as f32) }
    }

    /// Finish drawing and hand back the image.
    pub fn into_pixmap(self) -> Pixmap {
        self.pixmap
    }

    /// Fill a circle. Python: `canvas.drawCircle(x, y, r, paint)`.
    pub fn circle(&mut self, x: f64, y: f64, radius: f64, color: Rgba) {
        // `from_circle` gives None for a zero or negative radius; there is nothing to draw then.
        if let Some(path) = PathBuilder::from_circle(x as f32, y as f32, radius as f32) {
            self.pixmap.fill_path(&path, &paint(color), FillRule::Winding, self.transform, None);
        }
    }

    /// Fill the polygon with corners `points`. Python: a closed `skia.Path` drawn with the fill paint.
    pub fn polygon(&mut self, points: impl IntoIterator<Item = (f64, f64)>, color: Rgba) {
        let mut pb = PathBuilder::new();
        for (i, (x, y)) in points.into_iter().enumerate() {
            if i == 0 {
                pb.move_to(x as f32, y as f32);
            } else {
                pb.line_to(x as f32, y as f32);
            }
        }
        pb.close();
        if let Some(path) = pb.finish() {
            self.pixmap.fill_path(&path, &paint(color), FillRule::Winding, self.transform, None);
        }
    }

    /// Stroke a line through `points` with round ends. Python: a `skia.Path` of `lineTo`s drawn with
    /// the round-capped stroke paint.
    pub fn polyline(&mut self, points: impl IntoIterator<Item = (f64, f64)>, width: f64, color: Rgba) {
        let mut pb = PathBuilder::new();
        for (i, (x, y)) in points.into_iter().enumerate() {
            if i == 0 {
                pb.move_to(x as f32, y as f32);
            } else {
                pb.line_to(x as f32, y as f32);
            }
        }
        // `finish` gives None for a path with fewer than two points.
        if let Some(path) = pb.finish() {
            let stroke = Stroke { width: width as f32, line_cap: LineCap::Round, ..Stroke::default() };
            self.pixmap.stroke_path(&path, &paint(color), &stroke, self.transform, None);
        }
    }
}

/// An anti-aliased solid-colour paint.
fn paint(c: Rgba) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color_rgba8(c.r, c.g, c.b, c.a);
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_clamps_and_rounds() {
        let c = rgba(-5.0, 300.0, 12.9, 0.5);
        assert_eq!((c.r, c.g, c.b, c.a), (0, 255, 12, 128));
        assert_eq!(rgba(0.0, 0.0, 0.0, 1.2).a, 255);
        assert_eq!(rgba(0.0, 0.0, 0.0, -0.1).a, 0);
    }

    #[test]
    fn circle_paints_pixels_at_scale() {
        let mut canvas = Canvas::new(Pixmap::new(100, 100).unwrap(), 0.5);
        canvas.circle(100.0, 100.0, 20.0, rgba(255.0, 0.0, 0.0, 1.0)); // full-size (100,100) is (50,50) here
        let pixmap = canvas.into_pixmap();
        assert_eq!(pixmap.pixel(50, 50).unwrap().red(), 255);
        assert_eq!(pixmap.pixel(5, 5).unwrap().alpha(), 0);
    }
}
