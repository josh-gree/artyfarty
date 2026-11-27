//! Seeded random numbers, from the `rand` crate.
//!
//! The drawing code uses four operations; this is how Python's `random.Random` methods map onto `rand`:
//!
//! | Python                 | Rust                                |
//! |------------------------|-------------------------------------|
//! | `rnd.random()`         | `rng.random::<f64>()`               |
//! | `rnd.uniform(a, b)`    | `rng.random_range(a..=b)`           |
//! | `rnd.choice(items)`    | `items.choose(&mut rng).unwrap()`   |
//! | `rnd.shuffle(items)`   | `items.shuffle(&mut rng)`           |
//!
//! Use `a..=b` (inclusive), not `a..b`, for `uniform`: `rand` panics on an empty range, and `a..b` is empty
//! when `a == b`, which happens whenever a parameter like `drift` or `cornerJitter` is 0.
//!
//! The numbers do not match Python's. The same seed gives the same numbers every run, which keeps renders
//! reproducible.

use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

// Re-export the `rand` traits that provide the methods in the table above, so other modules can get
// everything with `use crate::rng::*;`.
pub use rand::prelude::{IndexedRandom, RngExt, SliceRandom};

/// The generator type used everywhere. PCG's output for a given seed is guaranteed never to change
/// between versions of `rand_pcg` (unlike `rand`'s `StdRng`).
pub type Rng = Pcg64Mcg;

/// A generator for one seed. Python: `random.Random(seed)`.
pub fn new(seed: u64) -> Rng {
    Rng::seed_from_u64(seed)
}

/// An independent generator for layer `k` of a render with the given seed. Each layer of the image
/// (haze, cells, nest, ...) draws from its own stream, so using more random numbers in one layer does not
/// change any other layer. Python: `_stream(seed, k)` in render.py.
pub fn stream(seed: u64, k: u64) -> Rng {
    new(seed.wrapping_mul(1_000_003).wrapping_add(k.wrapping_mul(7919)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_numbers() {
        let (mut a, mut b) = (new(42), new(42));
        for _ in 0..100 {
            assert_eq!(a.random::<f64>(), b.random::<f64>());
        }
    }

    #[test]
    fn streams_differ() {
        assert_ne!(stream(42, 1).random::<f64>(), stream(42, 2).random::<f64>());
        assert_ne!(stream(42, 1).random::<f64>(), stream(43, 1).random::<f64>());
    }

    #[test]
    fn zero_width_range_is_fine() {
        // The reason for `..=`: a parameter at 0 makes ranges like uniform(-0, 0).
        assert_eq!(new(1).random_range(0.0..=0.0), 0.0);
    }
}
