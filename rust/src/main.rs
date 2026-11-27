//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod canvas;
mod noise;
mod params;
mod render;
mod rng;
mod universe;

use params::Params;
use render::Renderer;

fn main() {
    // Step 7 check: render a sheet of test marker strokes to a PNG.
    //   cargo run --release -- '<json overrides>' <out.png> [scale] [seed]
    let args: Vec<String> = std::env::args().collect();
    let overrides = args.get(1).map(String::as_str).unwrap_or("{}");
    let out = args.get(2).map(String::as_str).unwrap_or("out.png");
    let scale: f64 = args.get(3).map_or(1.0, |s| s.parse().expect("scale must be a number"));
    let seed: u64 = args.get(4).map_or(42, |s| s.parse().expect("seed must be a whole number"));

    let p = Params::default().with_overrides(overrides).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(2);
    });
    let start = std::time::Instant::now();
    let image = Renderer::new(p, seed).render_stroke_sheet(scale);
    let rendered = start.elapsed().as_secs_f64();
    image.save_png(out).expect("could not write the PNG");
    println!("wrote {out} ({}x{}): render {rendered:.2}s, PNG {:.2}s", image.width(), image.height(),
             start.elapsed().as_secs_f64() - rendered);
}
