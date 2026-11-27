//! Seeded fractal Perlin noise in [0, 1], from the `noise` crate. Python: `noise.py` (p5.js `noise()`
//! semantics on top of the `noise` package).
//!
//! The values do not match Python's, but the character does: 4 octaves, each at twice the frequency and
//! half the amplitude of the one before.

use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// Smooth noise for one seed. Python: `Perlin`.
pub struct Noise {
    fbm: Fbm<Perlin>,
}

impl Noise {
    pub fn new(seed: u64) -> Noise {
        // The crate's defaults are 6 octaves and lacunarity 2.094; Python's are 4 and 2.0.
        let fbm = Fbm::<Perlin>::new(seed as u32) // the crate takes a 32-bit seed; keep the low 32 bits
            .set_octaves(4)
            .set_lacunarity(2.0)
            .set_persistence(0.5);
        Noise { fbm }
    }

    /// 1D noise in [0, 1]. Python: `noise(x)`.
    ///
    /// The crate has no 1D noise, so this samples the 2D noise along the line y = 0. Along that line it
    /// already varies about as much as Python's 1D noise (standard deviation 0.107 vs 0.102).
    pub fn get1(&self, x: f64) -> f64 {
        to_unit(self.fbm.get([x, 0.0]))
    }

    /// 2D noise in [0, 1]. Python: `noise(x, y)`.
    pub fn get2(&self, x: f64, y: f64) -> f64 {
        to_unit(self.fbm.get([x, y]) * SCALE_2D)
    }
}

/// The crate's 2D noise varies more than Python's (standard deviation 0.130 vs 0.075 around 0.5), which
/// would make e.g. the paper mottling 1.7x stronger. Scaling it by 0.075 / 0.130 brings it back in line.
const SCALE_2D: f64 = 0.58;

/// Map the crate's roughly -1..1 output to 0..1, clamping any value that lands just outside.
fn to_unit(v: f64) -> f64 {
    (0.5 + 0.5 * v).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_range_and_varied() {
        let n = Noise::new(42);
        let values: Vec<f64> = (0..10_000).map(|i| n.get2(i as f64 * 0.137, i as f64 * 0.071)).collect();
        assert!(values.iter().all(|v| (0.0..=1.0).contains(v)));
        let (lo, hi) = values.iter().fold((1.0f64, 0.0f64), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(lo < 0.35 && hi > 0.65, "noise barely varies: {lo}..{hi}");
    }

    #[test]
    fn same_seed_same_values_different_seed_different_values() {
        let (a, b, c) = (Noise::new(7), Noise::new(7), Noise::new(8));
        assert_eq!(a.get2(1.3, 2.7), b.get2(1.3, 2.7));
        assert_ne!(a.get2(1.3, 2.7), c.get2(1.3, 2.7));
    }

    /// The noise varies about as much as Python's. Python, measured over the same 100,000 points with
    /// seed 42: 1D standard deviation 0.102, 2D 0.075.
    #[test]
    fn spread_similar_to_python() {
        fn sd(f: impl Fn(f64) -> f64) -> f64 {
            let v: Vec<f64> = (0..100_000).map(|i| f(i as f64)).collect();
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
        }
        let n = Noise::new(42);
        let sd1 = sd(|t| n.get1(t * 0.31));
        let sd2 = sd(|t| n.get2(t * 0.31, t * 0.17));
        assert!((0.08..0.13).contains(&sd1), "1D sd {sd1}");
        assert!((0.06..0.09).contains(&sd2), "2D sd {sd2}");
    }

    /// Noise is smooth: nearby inputs give nearby outputs. This is what makes it useful for wobble.
    #[test]
    fn smooth() {
        let n = Noise::new(1);
        for i in 0..1000 {
            let x = i as f64 * 0.37;
            assert!((n.get1(x) - n.get1(x + 0.001)).abs() < 0.01);
        }
    }
}
