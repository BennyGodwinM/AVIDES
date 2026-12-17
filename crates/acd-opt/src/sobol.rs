//! Sobol' low-discrepancy sequence (Antonov-Saleev Gray-code construction) with an optional
//! random digital shift, for design-of-experiments sampling.
//!
//! Direction numbers are the first 24 dimensions of the Joe-Kuo `new-joe-kuo-6.21201` table
//! (S. Joe and F. Y. Kuo, "Constructing Sobol sequences with better two-dimensional
//! projections", SIAM J. Sci. Comput. 30, 2635-2654, 2008) as shipped in SciPy's
//! `scipy/stats/_sobol_direction_numbers.npz` (BSD-3-Clause): each row is the primitive
//! polynomial (all coefficients, leading and trailing 1 included) and the initial direction
//! numbers `m_1 .. m_s`.

const BITS: usize = 30;

pub(crate) const JOE_KUO: [(u32, &[u32]); 24] = [
    (1, &[1]),
    (3, &[1]),
    (7, &[1, 3]),
    (11, &[1, 3, 1]),
    (13, &[1, 1, 1]),
    (19, &[1, 1, 3, 3]),
    (25, &[1, 3, 5, 13]),
    (37, &[1, 1, 5, 5, 17]),
    (41, &[1, 1, 5, 5, 5]),
    (47, &[1, 1, 7, 11, 19]),
    (55, &[1, 1, 5, 1, 1]),
    (59, &[1, 1, 1, 3, 11]),
    (61, &[1, 3, 5, 5, 31]),
    (67, &[1, 3, 3, 9, 7, 49]),
    (91, &[1, 1, 1, 15, 21, 21]),
    (97, &[1, 3, 1, 13, 27, 49]),
    (103, &[1, 1, 1, 15, 7, 5]),
    (109, &[1, 3, 1, 15, 13, 25]),
    (115, &[1, 1, 5, 5, 19, 61]),
    (131, &[1, 3, 7, 11, 23, 15, 103]),
    (137, &[1, 3, 7, 13, 13, 15, 69]),
    (143, &[1, 1, 3, 13, 7, 35, 63]),
    (145, &[1, 3, 5, 9, 1, 25, 53]),
    (157, &[1, 3, 1, 13, 9, 35, 107]),
];

/// Most dimensions this generator supports.
pub const MAX_DIM: usize = JOE_KUO.len();

fn direction_numbers(dim: usize) -> [u32; BITS] {
    let (poly, minit) = JOE_KUO[dim];
    let s = (32 - poly.leading_zeros() - 1) as usize;
    let mut m = [1u32; BITS];
    if s > 0 {
        m[..s].copy_from_slice(&minit[..s]);
        for k in s..BITS {
            let mut v = m[k - s] ^ (m[k - s] << s);
            for i in 1..s {
                if (poly >> (s - i)) & 1 == 1 {
                    v ^= m[k - i] << i;
                }
            }
            m[k] = v;
        }
    }
    let mut v = [0u32; BITS];
    for k in 0..BITS {
        v[k] = m[k] << (BITS - 1 - k);
    }
    v
}

/// `n` points of the `d`-dimensional Sobol' sequence in `[0, 1)^d`, starting at the origin.
/// With `seed = Some(s)` a seeded random digital shift (XOR of every coordinate with a random
/// 30-bit mask) scrambles the sequence, which keeps its low discrepancy and removes the
/// fixed origin point. `d` must be in `1..=MAX_DIM`.
pub fn sobol(n: usize, d: usize, seed: Option<u64>) -> Vec<Vec<f64>> {
    assert!(
        (1..=MAX_DIM).contains(&d),
        "sobol: dimension must be 1..={MAX_DIM}"
    );
    let dirs: Vec<[u32; BITS]> = (0..d).map(direction_numbers).collect();
    let mut state = seed.map(|s| {
        s.wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
    });
    let mut next_mask = || -> u32 {
        match state.as_mut() {
            None => 0,
            Some(x) => {
                *x = x
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (*x >> 34) as u32 & ((1u32 << BITS) - 1)
            }
        }
    };
    let shift: Vec<u32> = (0..d).map(|_| next_mask()).collect();
    let mut x = vec![0u32; d];
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            // Gray code: flip the direction number of the lowest zero bit of i - 1.
            let c = (!((i - 1) as u32)).trailing_zeros() as usize;
            for (xj, dj) in x.iter_mut().zip(&dirs) {
                *xj ^= dj[c.min(BITS - 1)];
            }
        }
        out.push(
            x.iter()
                .zip(&shift)
                .map(|(a, s)| f64::from(a ^ s) / f64::from(1u32 << BITS))
                .collect(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_points_match_the_known_unscrambled_sequence() {
        // Dimension 1 is the van der Corput sequence in base 2; dimension 2 (polynomial x + 1,
        // m1 = 1) is 0, 1/2, 1/4, 3/4 (Bratley and Fox 1988, Joe-Kuo 2008 first rows).
        let p = sobol(8, 2, None);
        let d0: Vec<f64> = p.iter().map(|r| r[0]).collect();
        let d1: Vec<f64> = p.iter().map(|r| r[1]).collect();
        assert_eq!(d0, vec![0.0, 0.5, 0.75, 0.25, 0.375, 0.875, 0.625, 0.125]);
        assert_eq!(d1, vec![0.0, 0.5, 0.25, 0.75, 0.375, 0.875, 0.125, 0.625]);
    }

    #[test]
    fn matches_scipy_unscrambled_sobol_for_eight_dimensions() {
        // scipy.stats.qmc.Sobol(d=8, scramble=False).random(16), SciPy 1.18.1.
        let want: [[f64; 8]; 16] = [
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5],
            [0.75, 0.25, 0.25, 0.25, 0.75, 0.75, 0.25, 0.75],
            [0.25, 0.75, 0.75, 0.75, 0.25, 0.25, 0.75, 0.25],
            [0.375, 0.375, 0.625, 0.875, 0.375, 0.125, 0.375, 0.875],
            [0.875, 0.875, 0.125, 0.375, 0.875, 0.625, 0.875, 0.375],
            [0.625, 0.125, 0.875, 0.625, 0.625, 0.875, 0.125, 0.125],
            [0.125, 0.625, 0.375, 0.125, 0.125, 0.375, 0.625, 0.625],
            [
                0.1875, 0.3125, 0.9375, 0.4375, 0.5625, 0.3125, 0.4375, 0.9375,
            ],
            [
                0.6875, 0.8125, 0.4375, 0.9375, 0.0625, 0.8125, 0.9375, 0.4375,
            ],
            [
                0.9375, 0.0625, 0.6875, 0.1875, 0.3125, 0.5625, 0.1875, 0.1875,
            ],
            [
                0.4375, 0.5625, 0.1875, 0.6875, 0.8125, 0.0625, 0.6875, 0.6875,
            ],
            [
                0.3125, 0.1875, 0.3125, 0.5625, 0.9375, 0.4375, 0.0625, 0.0625,
            ],
            [
                0.8125, 0.6875, 0.8125, 0.0625, 0.4375, 0.9375, 0.5625, 0.5625,
            ],
            [
                0.5625, 0.4375, 0.0625, 0.8125, 0.1875, 0.6875, 0.3125, 0.8125,
            ],
            [
                0.0625, 0.9375, 0.5625, 0.3125, 0.6875, 0.1875, 0.8125, 0.3125,
            ],
        ];
        let got = sobol(16, 8, None);
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.as_slice(), w.as_slice());
        }
    }

    #[test]
    fn power_of_two_blocks_are_stratified_in_every_dimension() {
        let n = 64;
        for scramble in [None, Some(7)] {
            let p = sobol(n, 6, scramble);
            for d in 0..6 {
                let mut slots = vec![0usize; n];
                for r in &p {
                    slots[(r[d] * n as f64) as usize] += 1;
                }
                assert!(slots.iter().all(|&c| c == 1), "dim {d}: {slots:?}");
            }
        }
    }

    #[test]
    fn scrambling_is_seeded_and_changes_the_points() {
        assert_eq!(sobol(5, 3, Some(1)), sobol(5, 3, Some(1)));
        assert_ne!(sobol(5, 3, Some(1)), sobol(5, 3, Some(2)));
        assert_ne!(sobol(5, 3, Some(1)), sobol(5, 3, None));
        assert!(sobol(100, 3, Some(1))
            .iter()
            .flatten()
            .all(|v| (0.0..1.0).contains(v)));
    }
}
