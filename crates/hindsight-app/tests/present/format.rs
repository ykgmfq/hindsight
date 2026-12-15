//! `present::format`: signs, rounding and units of the figures.

use hindsight_app::present::format::*;

#[test]
fn cents_carry_a_sign_and_one_decimal() {
    assert_eq!(cents(12.34), "+12.3");
    assert_eq!(cents(-4.0), "-4.0");
    assert_eq!(cents(0.5), "+0.5");
    assert_eq!(cents(-18.26), "-18.3");
    assert_eq!(cents(1234.56), "+1234.6");
}

#[test]
fn cents_that_round_to_zero_have_no_sign() {
    assert_eq!(cents(0.0), "0.0");
    assert_eq!(cents(-0.0), "0.0");
    assert_eq!(cents(0.04), "0.0");
    assert_eq!(cents(-0.04), "0.0");
    assert_eq!(cents(-0.049_999), "0.0");
}

#[test]
fn cents_round_at_the_displayed_precision() {
    assert_eq!(cents(0.05), "+0.1");
    assert_eq!(cents(-0.05), "-0.1");
    assert_eq!(cents(9.95), "+10.0");
    assert_eq!(cents(-9.96), "-10.0");
    assert_eq!(cents(0.149), "+0.1");
}

#[test]
fn cents_tenths_match_the_displayed_text() {
    for v in [-30.04, -0.05, -0.04, 0.0, 0.04, 0.05, 12.349, 12.35, 99.95] {
        let shown = cents(v).parse::<f64>().unwrap();
        assert_eq!(cents_tenths(v), (shown * 10.0).round() as i64, "{v}");
    }
    assert_eq!(cents_tenths(-0.04), 0);
}

#[test]
fn unsigned_cents_show_magnitudes_such_as_a_spread() {
    assert_eq!(cents_unsigned(4.24), "4.2");
    assert_eq!(cents_unsigned(0.0), "0.0");
}

#[test]
fn cents_text_names_the_unit() {
    assert_eq!(cents_text(-18.0), "-18.0 cents");
    assert_eq!(cents_text(2.34), "+2.3 cents");
    assert_eq!(cents_text(-0.01), "0.0 cents");
}

#[test]
fn milliseconds_carry_a_sign_and_no_decimals() {
    assert_eq!(ms(12.4), "+12");
    assert_eq!(ms(-5.0), "-5");
    assert_eq!(ms(-87.6), "-88");
    assert_eq!(ms(0.0), "0");
    assert_eq!(ms(-0.0), "0");
}

#[test]
fn milliseconds_round_at_the_displayed_precision() {
    assert_eq!(ms(0.5), "+1");
    assert_eq!(ms(-0.5), "-1");
    assert_eq!(ms(0.49), "0");
    assert_eq!(ms(-0.49), "0");
    assert_eq!(ms_whole(-0.49), 0);
    assert_eq!(ms_whole(-1.5), -2);
    assert_eq!(ms_whole(2.4), 2);
}

#[test]
fn milliseconds_text_and_magnitude() {
    assert_eq!(ms_text(31.0), "+31 ms");
    assert_eq!(ms_text(-0.2), "0 ms");
    assert_eq!(ms_unsigned(12.6), "13");
}

#[test]
fn tempo_is_whole_quarter_notes_per_minute() {
    assert_eq!(qpm(72.0), "72 qpm");
    assert_eq!(qpm(71.5), "72 qpm");
    assert_eq!(qpm(71.49), "71 qpm");
}

#[test]
fn percent_rounds_to_one_decimal() {
    assert_eq!(percent(12.34), "12.3%");
    assert_eq!(percent(0.0), "0.0%");
    assert_eq!(percent_signed(3.21), "+3.2%");
    assert_eq!(percent_signed(-3.26), "-3.3%");
    assert_eq!(percent_signed(-0.04), "0.0%");
    assert_eq!(percent_signed(0.0), "0.0%");
}

#[test]
fn sample_counts_read_n_equals() {
    assert_eq!(n_label(34), "n = 34");
    assert_eq!(n_label(0), "n = 0");
}

#[test]
fn values_that_are_not_numbers_show_a_dash() {
    for f in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(cents(f), "\u{2013}");
        assert_eq!(ms(f), "\u{2013}");
        assert_eq!(qpm(f), "\u{2013}");
        assert_eq!(percent(f), "\u{2013}");
        assert_eq!(cents_text(f), "\u{2013}");
    }
    assert_eq!(cents_tenths(f64::NAN), 0);
}
