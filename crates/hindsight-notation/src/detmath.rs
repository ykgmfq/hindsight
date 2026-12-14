//! Deterministic maths: only exactly rounded IEEE-754 operations and bit manipulation, so
//! results are identical on every platform.

use std::f64::consts::{LOG2_E, SQRT_2};

const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
const MANTISSA_MASK: u64 = 0x000f_ffff_ffff_ffff;
const EXP_BIAS: i64 = 1023;
/// 2^54, to bring subnormals into the normal range exactly.
const TWO_POW_54: f64 = 18_014_398_509_481_984.0;

/// Base-2 logarithm; NaN for negative or NaN input, `-inf` for zero.
pub fn log2(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return x;
    }
    let (x, bias) = if x.to_bits() & EXP_MASK == 0 {
        (x * TWO_POW_54, -54i64)
    } else {
        (x, 0)
    };
    let bits = x.to_bits();
    let mut exp = ((bits & EXP_MASK) >> 52) as i64 - EXP_BIAS + bias;
    // Mantissa in [1, 2).
    let mut m = f64::from_bits((bits & MANTISSA_MASK) | ((EXP_BIAS as u64) << 52));
    if m > SQRT_2 {
        m *= 0.5;
        exp += 1;
    }
    // ln(m) = 2 atanh(s), s = (m - 1) / (m + 1), |s| < 0.172.
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let mut series = 0.0;
    let mut k = 31.0;
    while k >= 1.0 {
        series = series * s2 + 1.0 / k;
        k -= 2.0;
    }
    exp as f64 + 2.0 * s * series * LOG2_E
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_for_powers_of_two() {
        for e in -1022..=1023 {
            let x = f64::from_bits(((e + EXP_BIAS) as u64) << 52);
            assert_eq!(log2(x), e as f64, "log2(2^{e})");
        }
        assert_eq!(log2(1.0), 0.0);
        assert_eq!(log2(0.5), -1.0);
        assert_eq!(log2(1024.0), 10.0);
    }

    #[test]
    fn monotonic() {
        let mut previous = log2(0.001);
        let mut x = 0.001;
        while x < 1000.0 {
            x *= 1.0001;
            let y = log2(x);
            assert!(y >= previous, "log2 decreased at {x}");
            previous = y;
        }
        assert!(log2(1.0) < log2(1.000_000_000_000_001));
    }

    // The reference values are written out by hand instead of using `std::f64::consts`.
    #[allow(clippy::approx_constant)]
    #[test]
    fn agrees_with_reference_values() {
        for (x, expected) in [
            (1.5, 0.584_962_500_721_156),
            (3.0, 1.584_962_500_721_156),
            (10.0, 3.321_928_094_887_362),
        ] {
            assert!((log2(x) - expected).abs() < 1e-9, "log2({x}) = {}", log2(x));
        }
    }

    #[test]
    fn special_values() {
        assert!(log2(f64::NAN).is_nan());
        assert!(log2(-1.0).is_nan());
        assert_eq!(log2(0.0), f64::NEG_INFINITY);
        assert_eq!(log2(f64::INFINITY), f64::INFINITY);
        assert_eq!(log2(f64::from_bits(1)), -1074.0);
    }
}
