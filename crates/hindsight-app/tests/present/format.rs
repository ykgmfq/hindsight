//! `present::format`: signs, rounding and units of the figures (whole cents, 10 ms, whole percent).

use hindsight_app::present::format::*;

#[test]
fn the_steps_are_the_contract_values() {
    assert_eq!(CENTS_STEP, 1.0);
    assert_eq!(MS_STEP, 10.0);
    assert_eq!(PERCENT_STEP, 1.0);
}

#[test]
fn cents_are_whole_and_carry_a_sign() {
    assert_eq!(cents(12.34), "+12");
    assert_eq!(cents(-4.0), "-4");
    assert_eq!(cents(17.6), "+18");
    assert_eq!(cents(-18.26), "-18");
    assert_eq!(cents(1234.56), "+1235");
}

#[test]
fn cents_that_round_to_zero_have_no_sign() {
    for v in [0.0, -0.0, 0.4, -0.4, -0.49, 0.499_999] {
        assert_eq!(cents(v), "0", "{v}");
    }
}

#[test]
fn a_half_cent_rounds_away_from_zero() {
    assert_eq!(cents(0.5), "+1");
    assert_eq!(cents(-0.5), "-1");
    assert_eq!(cents(2.5), "+3");
    assert_eq!(cents(-2.5), "-3");
}

#[test]
fn the_cent_step_equals_the_shown_text() {
    for v in [-30.4, -2.5, -0.5, -0.4, 0.0, 0.4, 0.5, 12.49, 12.5, 99.95] {
        assert_eq!(cents_step(v), cents(v).parse::<i64>().unwrap(), "{v}");
    }
    assert_eq!(cents_step(-0.4), 0);
}

#[test]
fn unsigned_cents_show_magnitudes_such_as_a_spread() {
    assert_eq!(cents_unsigned(4.24), "4");
    assert_eq!(cents_unsigned(4.5), "5");
    assert_eq!(cents_unsigned(0.0), "0");
}

#[test]
fn cents_text_names_the_unit() {
    assert_eq!(cents_text(-18.0), "-18 cents");
    assert_eq!(cents_text(2.34), "+2 cents");
    assert_eq!(cents_text(-0.01), "0 cents");
}

#[test]
fn milliseconds_are_the_nearest_ten() {
    assert_eq!(ms(12.4), "+10");
    assert_eq!(ms(-5.0), "-10");
    assert_eq!(ms(-87.6), "-90");
    assert_eq!(ms(0.0), "0");
    assert_eq!(ms(-0.0), "0");
}

#[test]
fn milliseconds_round_at_the_step() {
    assert_eq!(ms(4.0), "0");
    assert_eq!(ms(-4.0), "0");
    assert_eq!(ms(4.99), "0");
    assert_eq!(ms(5.0), "+10");
    assert_eq!(ms(-5.0), "-10");
    assert_eq!(ms(-15.0), "-20");
    assert_eq!(ms(15.0), "+20");
    assert_eq!(ms(24.9), "+20");
}

#[test]
fn the_millisecond_step_equals_the_shown_text() {
    for v in [-87.6, -15.0, -5.0, -4.9, 0.0, 4.9, 5.0, 14.9, 15.0, 31.0] {
        assert_eq!(ms_step(v), ms(v).parse::<i64>().unwrap(), "{v}");
    }
    assert_eq!(ms_step(-4.0), 0);
    assert_eq!(ms_step(-15.0), -20);
}

#[test]
fn milliseconds_text_and_magnitude() {
    assert_eq!(ms_text(31.0), "+30 ms");
    assert_eq!(ms_text(-0.2), "0 ms");
    assert_eq!(ms_text(-4.0), "0 ms");
    assert_eq!(ms_unsigned(12.6), "10");
    assert_eq!(ms_unsigned(15.0), "20");
}

#[test]
fn tempo_is_whole_quarter_notes_per_minute() {
    assert_eq!(qpm(72.0), "72 qpm");
    assert_eq!(qpm(71.5), "72 qpm");
    assert_eq!(qpm(71.49), "71 qpm");
}

#[test]
fn percent_is_whole() {
    assert_eq!(percent(12.34), "12%");
    assert_eq!(percent(12.5), "13%");
    assert_eq!(percent(0.0), "0%");
    assert_eq!(percent(0.4), "0%");
    assert_eq!(percent_signed(3.21), "+3%");
    assert_eq!(percent_signed(-3.5), "-4%");
    assert_eq!(percent_signed(-0.4), "0%");
    assert_eq!(percent_signed(0.0), "0%");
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
    assert_eq!(cents_step(f64::NAN), 0);
    assert_eq!(ms_step(f64::NAN), 0);
}
