//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod params;
mod rng;

use params::{Params, Value, build_palette, PARAM_SPACE};

fn main() {
    // Step 1 check: print the defaults and a shifted palette, to compare with Python.
    let p = Params::defaults();
    for param in PARAM_SPACE {
        let shown = match param.kind {
            params::Kind::Enum { .. } => p.text(param.key).to_string(),
            _ => p.num(param.key).to_string(),
        };
        println!("{:<9} {:<13} {}", param.group, param.key, shown);
    }

    let mut shifted = Params::defaults();
    shifted.set("palette", Value::Text("riso".into())).unwrap();
    shifted.set("hueShift", Value::Num(40.0)).unwrap();
    shifted.set("saturation", Value::Num(0.6)).unwrap();
    println!("riso +40deg x0.6: {:?}", build_palette(&shifted));

    // Step 2 check: the same seed gives the same numbers every time.
    use rng::{IndexedRandom, RngExt, SliceRandom};
    for _ in 0..2 {
        let mut r = rng::new(42);
        let xs: Vec<String> = (0..4).map(|_| format!("{:.6}", r.random::<f64>())).collect();
        let pick = [7, 8, 9].choose(&mut r).unwrap();
        let mut deck = [1, 2, 3, 4, 5];
        deck.shuffle(&mut r);
        println!("seed 42: {}  uniform(-46, 46) = {:.3}  choice = {pick}  shuffle = {deck:?}",
                 xs.join(" "), r.random_range(-46.0..=46.0));
    }
}
