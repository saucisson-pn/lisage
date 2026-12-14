//! Statement A6 (M2-4 suite home, delivered by issue #24): the
//! reduction-explanation duality - the counting fold re-explicates
//! what the reductions absorbed, and the regularity of the absorbed
//! buys the exponentiation: O(log n) matrix products instead of the
//! n - 1 steps of the recurrence walk (the philosophers document,
//! section 7, the explicitation of D-abs). The window and the
//! philosophers instantiate the duality on independent lanes - the
//! language enumeration, the pool diagram, the two-track recurrence,
//! the matrix power - that must agree wherever their ranges overlap.
//! The left-handed philosopher is the counter-test (section 9.4):
//! the irregular class shifts the constant, ratio 1.2887, not the
//! exponent. The cost prediction is falsifiable: the exponentiation
//! spends a logarithmic number of products, pinned against the
//! linear walk.

mod common;

use std::collections::HashMap;

use common::window_arena;
use common::window_diagram;
use common::window_weight;
use lisage_bench::philosophers;
use lisage_bench::window;

/// A two-by-two matrix over the wide lane.
type Matrix = [[u128; 2]; 2];

fn multiply(left: &Matrix, right: &Matrix) -> Matrix {
    let mut product = [[0u128; 2]; 2];
    for row in 0..2 {
        for column in 0..2 {
            for index in 0..2 {
                product[row][column] += left[row][index] * right[index][column];
            }
        }
    }
    product
}

/// The matrix power by squaring, counting the products spent.
fn counted_power(matrix: &Matrix, exponent: u32, products: &mut usize) -> Matrix {
    let mut result = [[1u128, 0], [0, 1]];
    let mut base = *matrix;
    let mut remaining = exponent;
    while remaining > 0 {
        if remaining & 1 == 1 {
            result = multiply(&result, &base);
            *products += 1;
        }
        base = multiply(&base, &base);
        *products += 1;
        remaining >>= 1;
    }
    result
}

/// One step of the philosophers recurrence, both tracks: the
/// designated reading and the anchor reading walk the same matrix
/// [[2, 1], [2, 0]] from swapped initial conditions.
fn step(track: (u128, u128)) -> (u128, u128) {
    let (first, second) = track;
    (2 * first + second, 2 * first)
}

/// |R_n| by the two-track recurrence: 2 a0(n-1) + a1(n-1) +
/// 2 b0(n-1), the designated track from (1, 0), the anchor track
/// from (0, 1).
fn right_handed(size: u32) -> u128 {
    let mut designated = (1u128, 0);
    let mut anchor = (0u128, 1);
    for _ in 0..size - 1 {
        designated = step(designated);
        anchor = step(anchor);
    }
    2 * designated.0 + designated.1 + 2 * anchor.0
}

/// |R'_n| by the enriched recurrence of the left-handed variant
/// (section 9.4): 2 a0(n-1) + 2 a1(n-1) + 2 b0(n-1) + b1(n-1).
fn left_handed(size: u32) -> u128 {
    let mut designated = (1u128, 0);
    let mut anchor = (0u128, 1);
    for _ in 0..size - 1 {
        designated = step(designated);
        anchor = step(anchor);
    }
    2 * designated.0 + 2 * designated.1 + 2 * anchor.0 + anchor.1
}

/// A6, the window instance on four lanes: the language enumeration
/// (the naive model, k <= 5), the pool diagram weighted fold (the
/// flat pool re-explicates the absorbed edges as its cardinal
/// weights, k <= 8), the recurrence n_E(l) = 2 n_E(l-1) + n_L(l-1),
/// n_L(l) = n_L(l-1) (the explicitation of the absorbed free run),
/// and the matrix power [[2, 1], [0, 1]] (the regularity of the
/// absorbed buys the exponentiation, k <= 24: 33 554 431 words at
/// k = 24).
#[test]
fn test_a6_the_window_count_reads_on_four_lanes() {
    let matrix = [[2u128, 1], [0, 1]];
    for size in 1..=24u32 {
        // Lane 3: the recurrence, n_E(0) = n_L(0) = 1, the linear
        // track constant (the free run stays a single lane).
        let mut exponential = 1u128;
        let linear = 1u128;
        for _ in 0..size {
            exponential = 2 * exponential + linear;
        }
        // Lane 4: the matrix power applied to (1, 1).
        let mut products = 0;
        let powered = counted_power(&matrix, size, &mut products);
        let composed = powered[0][0] + powered[0][1];
        assert_eq!(
            exponential, composed,
            "the recurrence equals the matrix power, k = {size}"
        );
        assert_eq!(
            exponential,
            (1u128 << (size + 1)) - 1,
            "the count is 2^(k+1) - 1, k = {size}"
        );
        if size <= 5 {
            let enumerated = window::language(size as usize).len() as u128;
            assert_eq!(
                exponential, enumerated,
                "the enumeration agrees, k = {size}"
            );
        }
        if size <= 8 {
            let mut pool = window_arena();
            let root = window_diagram(&mut pool, size as usize);
            let mut memo = HashMap::new();
            let folded = window_weight(&pool, root, size, &mut memo);
            assert_eq!(
                exponential,
                u128::from(folded),
                "the pool fold agrees, k = {size}"
            );
        }
    }
    assert_eq!((1u128 << 25) - 1, 33_554_431);
}

/// A6, the philosophers instance: the counting fold of the pool is
/// the explanation of D-abs - the absorbed regular run re-unfolds
/// into the two-track recurrence, and the fold lane of the bench
/// (the matrix power, the |R_n| of the golden thread sections 0 and
/// 6.2) agrees with it on the verified range: the golden pins at
/// n = 3..7 and the exact count at n = 20.
#[test]
fn test_a6_the_philosophers_fold_explicates_the_absorbed() {
    let pins = [20u128, 56, 152, 416, 1136];
    let matrix = [[2u128, 1], [2, 0]];
    for (index, size) in (3..=7u32).enumerate() {
        let recurrence = right_handed(size);
        assert_eq!(recurrence, pins[index], "the recurrence pins |R_{size}|");
        let mut products = 0;
        let powered = counted_power(&matrix, size, &mut products);
        assert_eq!(
            recurrence,
            powered[0][0] + powered[1][1],
            "the matrix power agrees at n = {size}"
        );
        assert_eq!(
            philosophers::fold_count(size),
            pins[index] as u64,
            "the bench fold lane agrees at n = {size}"
        );
    }
    assert_eq!(right_handed(20), 536_754_176, "|R_20| is verified exact");
    assert_eq!(philosophers::fold_count(20), 536_754_176);
    let mut products = 0;
    let powered = counted_power(&matrix, 20, &mut products);
    assert_eq!(powered[0][0] + powered[1][1], 536_754_176);
}

/// A6, the left-handed counter-test (section 9.4): one irregular
/// philosopher shifts the constant, not the exponent - |R'_n| pins
/// its own values at n = 4..7, |R'_20| is exact, and the ratio
/// |R'_n| / |R_n| stays 1.2887 (within 0.01) over the whole range.
#[test]
fn test_a6_the_left_hander_shifts_the_constant() {
    let pins = [72u128, 196, 536, 1464];
    for (index, size) in (4..=7u32).enumerate() {
        assert_eq!(
            left_handed(size),
            pins[index],
            "the enriched recurrence pins |R'_{size}|"
        );
    }
    assert_eq!(left_handed(20), 691_701_760, "|R'_20| is verified exact");
    for size in 4..=20u32 {
        let ratio = left_handed(size) as f64 / right_handed(size) as f64;
        assert!(
            (ratio - 1.2887).abs() <= 0.01,
            "the ratio stays constant, n = {size}: {ratio}"
        );
    }
}

/// A6, the cost prediction is falsifiable: the exponentiation spends
/// a logarithmic number of products where the recurrence walks
/// n - 1 steps, and the wide lane carries the philosophers count
/// beyond the u64 range of the bench fold: |R_50| exceeds it, the
/// recurrence and the matrix power still agree on it.
#[test]
fn test_a6_the_cost_duality_is_falsifiable() {
    let matrix = [[2u128, 1], [2, 0]];
    for size in [8u32, 12, 20, 24, 50] {
        let mut products = 0;
        counted_power(&matrix, size, &mut products);
        let bits = 32 - size.leading_zeros() as usize;
        assert!(
            products <= 2 * bits,
            "the exponentiation stays logarithmic, n = {size}: {products} products"
        );
        assert!(
            products < size as usize - 1,
            "the recurrence walk is linear, n = {size}"
        );
    }
    // The wide lane at n = 50: beyond the u64 fold, exact on both
    // lanes (the value was fixed by the pre-Rust simulation, the
    // document verifies the range without printing it).
    let mut products = 0;
    let powered = counted_power(&matrix, 50, &mut products);
    assert_eq!(right_handed(50), powered[0][0] + powered[1][1]);
    assert_eq!(right_handed(50), 6_674_804_959_067_733_229_568);
    assert!(
        right_handed(50) > u128::from(u64::MAX),
        "|R_50| exceeds the u64 lane"
    );
}
