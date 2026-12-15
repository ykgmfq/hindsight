//! Numbers as the player reads them: the shown value is the rounded value, so a figure that
//! rounds to zero never carries a sign and two figures that look equal are equal.

use crate::i18n::{ptr, tr};

const MISSING: &str = "\u{2013}";

/// `v` scaled and rounded to a whole number, or `None` for a value that is not finite.
fn fixed(v: f64, scale: f64) -> Option<i64> {
    v.is_finite().then(|| (v * scale).round() as i64)
}

/// Tenths as a decimal; a zero never carries a sign.
fn tenths_text(t: i64, signed: bool) -> String {
    let sign = if t < 0 {
        "-"
    } else if t > 0 && signed {
        "+"
    } else {
        ""
    };
    format!("{sign}{}.{}", t.abs() / 10, t.abs() % 10)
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

/// Puts `text` into the `{value}` placeholder of a translated unit template.
fn with_unit(text: String, template: String) -> String {
    template.replace("{value}", &text)
}

/// Cents at the displayed precision of 0.1, as tenths of a cent.
pub fn cents_tenths(v: f64) -> i64 {
    fixed(v, 10.0).unwrap_or(0)
}

/// Milliseconds at the displayed precision of 1.
pub fn ms_whole(v: f64) -> i64 {
    fixed(v, 1.0).unwrap_or(0)
}

/// A deviation in cents with its sign: `+12.3`, `-4.0`, `0.0`.
pub fn cents(v: f64) -> String {
    fixed(v, 10.0).map_or_else(|| MISSING.to_string(), |t| tenths_text(t, true))
}

/// A magnitude in cents, such as a spread: `4.2`.
pub fn cents_unsigned(v: f64) -> String {
    fixed(v, 10.0).map_or_else(|| MISSING.to_string(), |t| tenths_text(t, false))
}

/// A deviation in cents with its unit: `-18.0 cents`.
pub fn cents_text(v: f64) -> String {
    match fixed(v, 10.0) {
        Some(t) => with_unit(tenths_text(t, true), tr("{value} cents")),
        None => MISSING.to_string(),
    }
}

/// An onset deviation in milliseconds with its sign: `+12`, `-5`, `0`.
pub fn ms(v: f64) -> String {
    fixed(v, 1.0).map_or_else(|| MISSING.to_string(), |n| whole_text(n, true))
}

/// A magnitude in milliseconds: `13`.
pub fn ms_unsigned(v: f64) -> String {
    fixed(v, 1.0).map_or_else(|| MISSING.to_string(), |n| whole_text(n, false))
}

/// An onset deviation in milliseconds with its unit: `+31 ms`.
pub fn ms_text(v: f64) -> String {
    match fixed(v, 1.0) {
        Some(n) => with_unit(whole_text(n, true), tr("{value} ms")),
        None => MISSING.to_string(),
    }
}

/// A tempo in quarter notes per minute, whole: `72 qpm`.
pub fn qpm(v: f64) -> String {
    match fixed(v, 1.0) {
        Some(n) => with_unit(whole_text(n, false), tr("{value} qpm")),
        None => MISSING.to_string(),
    }
}

/// A share in percent: `12.3%`.
pub fn percent(v: f64) -> String {
    match fixed(v, 10.0) {
        Some(t) => with_unit(tenths_text(t, false), tr("{value}%")),
        None => MISSING.to_string(),
    }
}

/// A change in percent with its sign, such as tempo drift: `+3.2%`.
pub fn percent_signed(v: f64) -> String {
    match fixed(v, 10.0) {
        Some(t) => with_unit(tenths_text(t, true), tr("{value}%")),
        None => MISSING.to_string(),
    }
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
