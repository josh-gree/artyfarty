//! The universe sampler: sample number `n` → a complete, coherent set of parameters.
//! Python: `sample_universe` in params.py.
//!
//! Each parameter has a `mutate` chance of being drawn at random from its range; otherwise it keeps its
//! default. A few fix-ups then keep the result coherent. The same `n` always gives the same parameters
//! (but not the same parameters as Python's sample `n`).

use serde_json::json;

use crate::params::{Ink, JsonMap, Paper, Param, Params, Range, PARAM_SPACE};
use crate::rng::{self, IndexedRandom, Rng, RngExt};

/// The default `mutate`: each parameter has a 55% chance of being sampled.
pub const DEFAULT_MUTATE: f64 = 0.55;

/// Draw universe sample `n`. `mutate` (0..1) is the chance each parameter moves away from its default:
/// 0 gives the defaults, 1 samples everything.
pub fn sample_universe(n: u64, mutate: f64) -> Params {
    let mut rng = rng::new(n);

    // 1. Every parameter except the late ones: sampled with probability `mutate`.
    let mut sampled = JsonMap::new();
    for param in PARAM_SPACE.iter().filter(|p| !p.late) {
        if rng.random::<f64>() < mutate {
            sampled.insert(param.key.to_string(), sample_value(param, &mut rng));
        }
    }
    let mut p = Params::default()
        .with_override_map(sampled)
        .expect("sampled values always fit their parameters");

    // 2. Fix-ups that keep the combination coherent.
    if rng.random::<f64>() < 0.5 {
        p.rows = p.cols; // square grids half the time
    }
    if p.weight_max < p.weight_min {
        std::mem::swap(&mut p.weight_min, &mut p.weight_max);
    }
    if p.chaos_end < p.chaos_start + 0.05 {
        p.chaos_end = round3(p.chaos_start + 0.05 + rng.random::<f64>() * 0.3);
    }
    if p.paper == Paper::Night {
        p.ink = Ink::Chalk; // dark paper needs the light ink
    } else if p.ink == Ink::Chalk {
        p.ink = Ink::Black; // and light paper must not get it
    }

    // 3. The late parameters, drawn last so that adding them did not change the draws above.
    let mut late = JsonMap::new();
    for param in PARAM_SPACE.iter().filter(|p| p.late) {
        if rng.random::<f64>() < mutate {
            late.insert(param.key.to_string(), sample_value(param, &mut rng));
        }
    }
    p.with_override_map(late).expect("sampled values always fit their parameters")
}

/// A random value for one parameter, as JSON.
fn sample_value(param: &Param, rng: &mut Rng) -> serde_json::Value {
    match param.range {
        Range::Num(lo, hi) => json!(round3(rng.random_range(lo..=hi))),
        Range::Int(lo, hi) => json!(rng.random_range(lo..=hi)),
        Range::Choice(options) => json!(options.choose(rng).expect("choice lists are not empty")),
    }
}

/// Round to 3 decimal places, so sampled values print tidily. Python: `round(v, 3)`.
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_n_same_params() {
        assert_eq!(sample_universe(5, DEFAULT_MUTATE), sample_universe(5, DEFAULT_MUTATE));
        assert_ne!(sample_universe(5, DEFAULT_MUTATE), sample_universe(6, DEFAULT_MUTATE));
    }

    #[test]
    fn mutate_zero_gives_defaults() {
        for n in 0..50 {
            assert_eq!(sample_universe(n, 0.0), Params::default());
        }
    }

    /// Every sampled value is inside its range, and the fix-ups hold.
    #[test]
    fn samples_are_in_range_and_coherent() {
        for n in 0..2000 {
            let p = sample_universe(n, DEFAULT_MUTATE);
            let json = serde_json::to_value(&p).unwrap();
            for param in PARAM_SPACE {
                let v = &json[param.key];
                match param.range {
                    // chaosEnd may be pushed past its range by the fix-up, up to 0.7 + 0.05 + 0.3.
                    Range::Num(lo, _) if param.key == "chaosEnd" => {
                        assert!((lo..=1.05).contains(&v.as_f64().unwrap()), "sample {n}: chaosEnd = {v}")
                    }
                    Range::Num(lo, hi) => {
                        assert!((lo..=hi).contains(&v.as_f64().unwrap()), "sample {n}: {} = {v}", param.key)
                    }
                    Range::Int(lo, hi) => {
                        let v = v.as_u64().unwrap() as u32;
                        assert!((lo..=hi).contains(&v), "sample {n}: {} = {v}", param.key)
                    }
                    Range::Choice(options) => assert!(options.contains(&v.as_str().unwrap())),
                }
            }
            assert!(p.weight_min <= p.weight_max, "sample {n}");
            assert!(p.chaos_end >= p.chaos_start + 0.05 - 1e-9, "sample {n}");
            assert_eq!(p.paper == Paper::Night, p.ink == Ink::Chalk, "sample {n}");
        }
    }
}
