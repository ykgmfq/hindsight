//! Numbers as the player reads them: whole cents, milliseconds to the nearest 10 and whole
//! percent. The shown value is the rounded value, so a figure that rounds to zero never carries a
//! sign and two figures that look equal are equal.

use crate::i18n::{ptr, tr};

const MISSING: &str = "\u{2013}";

/// The finest step cents are shown in.
pub const CENTS_STEP: f64 = 1.0;

/// The finest step milliseconds are shown in: the onset detection works on frames of about 10 ms.
pub const MS_STEP: f64 = 10.0;

/// The finest step percentages are shown in.
pub const PERCENT_STEP: f64 = 1.0;

/// `v` as a number of `step`s, rounded half away from zero, or `None` for a value that is not
/// finite.
fn steps(v: f64, step: f64) -> Option<i64> {
    v.is_finite().then(|| (v / step).round() as i64)
}

/// A whole number; a zero never carries a sign.
fn whole_text(n: i64, signed: bool) -> String {
    match n {
        0 => "0".to_string(),
        n if n < 0 => format!("-{}", n.abs()),
        n if signed => format!("+{n}"),
        n => n.to_string(),
    }
}

/// `v` in `step`s as text, or the dash.
fn text(v: f64, step: f64, signed: bool) -> String {
    steps(v, step).map_or_else(
        || MISSING.to_string(),
        |n| whole_text(n * step as i64, signed),
    )
}

/// `v` in `step`s as text with a unit template, or the dash.
fn text_with_unit(v: f64, step: f64, signed: bool, template: String) -> String {
    match steps(v, step) {
        Some(n) => with_unit(whole_text(n * step as i64, signed), template),
        None => MISSING.to_string(),
    }
}

/// Puts `text` into the `{value}` placeholder of a translated unit template.
fn with_unit(text: String, template: String) -> String {
    template.replace("{value}", &text)
}

/// Cents as shown, in whole cents. Zero for a value that is not finite.
pub fn cents_step(v: f64) -> i64 {
    steps(v, CENTS_STEP).unwrap_or(0) * CENTS_STEP as i64
}

/// Milliseconds as shown, to the nearest 10. Zero for a value that is not finite.
pub fn ms_step(v: f64) -> i64 {
    steps(v, MS_STEP).unwrap_or(0) * MS_STEP as i64
}

/// A deviation in cents with its sign: `+12`, `-4`, `0`.
pub fn cents(v: f64) -> String {
    text(v, CENTS_STEP, true)
}

/// A magnitude in cents, such as a spread: `4`.
pub fn cents_unsigned(v: f64) -> String {
    text(v, CENTS_STEP, false)
}

/// A deviation in cents with its unit: `-18 cents`.
pub fn cents_text(v: f64) -> String {
    text_with_unit(v, CENTS_STEP, true, tr("{value} cents"))
}

/// An onset deviation in milliseconds with its sign, to the nearest 10: `+10`, `-20`, `0`.
pub fn ms(v: f64) -> String {
    text(v, MS_STEP, true)
}

/// A magnitude in milliseconds, to the nearest 10: `20`.
pub fn ms_unsigned(v: f64) -> String {
    text(v, MS_STEP, false)
}

/// An onset deviation in milliseconds with its unit, to the nearest 10: `+30 ms`.
pub fn ms_text(v: f64) -> String {
    text_with_unit(v, MS_STEP, true, tr("{value} ms"))
}

/// A magnitude in milliseconds with its unit, to the nearest 10: `20 ms`. The direction is
/// already in the words it joins.
pub fn ms_magnitude_text(v: f64) -> String {
    text_with_unit(v.abs(), MS_STEP, false, tr("{value} ms"))
}

/// A tempo in quarter notes per minute, whole: `72 qpm`.
pub fn qpm(v: f64) -> String {
    text_with_unit(v, 1.0, false, tr("{value} qpm"))
}

/// A share in percent, whole: `12%`.
pub fn percent(v: f64) -> String {
    text_with_unit(v, PERCENT_STEP, false, tr("{value}%"))
}

/// A change in percent with its sign, such as tempo drift: `+3%`.
pub fn percent_signed(v: f64) -> String {
    text_with_unit(v, PERCENT_STEP, true, tr("{value}%"))
}

/// The sample size beside a figure: `n = 34`.
pub fn n_label(n: usize) -> String {
    tr("n = {n}").replace("{n}", &n.to_string())
}

/// A cello position as the report names it: `open`, `half`, `thumb`, a numeral such as `II`, or
/// a numeral with `-ext`. Numerals are shown as they are.
pub fn position_words(name: &str) -> String {
    match name {
        "open" => ptr("position", "open"),
        "half" => ptr("position", "half"),
        "thumb" => ptr("position", "thumb"),
        other => match other.strip_suffix("-ext") {
            Some(base) => ptr("position", "{position}-ext").replace("{position}", base),
            None => other.to_string(),
        },
    }
}

/// A subdivision key of the report: `beat`, `other`, or a fraction, which is shown as it is.
pub fn subdivision_words(name: &str) -> String {
    match name {
        "beat" => ptr("subdivision", "beat"),
        "other" => ptr("subdivision", "other"),
        other => other.to_string(),
    }
}
