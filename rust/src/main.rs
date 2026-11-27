//! lazurus: generative marker-grid images (Rust port of the Python `lazurus` package).

mod params;
mod noise;
mod rng;
mod universe;

use params::Params;
use universe::{sample_universe, DEFAULT_MUTATE};

fn main() {
    // Check: a few universe samples, showing only what differs from the defaults.
    let defaults = serde_json::to_value(Params::default()).unwrap();
    for n in [1, 2, 3, 2307] {
        let sample = serde_json::to_value(sample_universe(n, DEFAULT_MUTATE)).unwrap();
        let changed: Vec<String> = sample
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, v)| defaults[k.as_str()] != **v)
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        println!("sample {n}: {} changed: {}\n", changed.len(), changed.join(" "));
    }

    // Step 4 check: a short run of 1D noise, twice with the same seed to show it repeats.
    for _ in 0..2 {
        let n = noise::Noise::new(42);
        let xs: Vec<String> = (0..8).map(|i| format!("{:.3}", n.get1(i as f64 * 0.1))).collect();
        println!("noise seed 42, x = 0.0..0.7: {}", xs.join(" "));
    }
}
