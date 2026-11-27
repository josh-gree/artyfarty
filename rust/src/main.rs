//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod params;
mod rng;

use params::Params;

fn main() {
    // Check: the defaults as JSON, and overrides applied on top.
    let p = Params::default();
    println!("{}", serde_json::to_string_pretty(&p).unwrap());

    let shifted = p.with_overrides(r#"{"palette": "riso", "hueShift": 40, "saturation": 0.6}"#).unwrap();
    println!("riso +40deg x0.6: {:?}", shifted.palette_colors());

    match p.with_overrides(r#"{"colls": 14}"#) {
        Ok(_) => println!("unexpectedly accepted"),
        Err(e) => println!("typo rejected: {e}"),
    }
}
