//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod noise;
mod params;
mod render;
mod rng;
mod universe;

use params::Params;
use render::Renderer;

fn main() {
    // Step 5 check: print the render geometry for the JSON overrides given as the first argument, e.g.
    //   cargo run -- '{"cols": 14, "field": "radial"}'
    // The same numbers are printed by a Python script, so the two outputs can be diffed.
    let overrides = std::env::args().nth(1).unwrap_or_else(|| "{}".to_string());
    let p = Params::default().with_overrides(&overrides).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(2);
    });
    let r = Renderer::new(p, 42);

    let f = |v: f64| format!("{v:.6}");
    let rect = |r: render::Rect| format!("{} {} {} {}", f(r.x0), f(r.y0), f(r.x1), f(r.y1));
    println!("cell {} cs {} pitch {} {} origin {} {}", f(r.cell), f(r.cs), f(r.pitch_x), f(r.pitch_y), f(r.gx0), f(r.gy0));
    println!("safe {}", rect(r.safe));
    println!("bounds cell {} | ring {} | extra {} | shard_c {}",
             rect(r.bounds.cell), rect(r.bounds.ring), rect(r.bounds.extra), rect(r.bounds.shard_c));
    println!("L {} map(900,940) {} {} map(1615,1625) {} {}",
             f(r.l), f(r.mx(900.0)), f(r.my(940.0)), f(r.mx(1615.0)), f(r.my(1625.0)));
    for row in 0..r.rows {
        for col in 0..r.cols {
            let (u, v) = r.field_uv(col, row);
            println!("cell {col},{row} u {} v {} gd {} core {}", f(u), f(v), f(r.geom_disorder(u, v)), f(r.chaos_core(u, v)));
        }
    }
}
