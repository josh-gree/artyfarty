//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod params;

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
}
