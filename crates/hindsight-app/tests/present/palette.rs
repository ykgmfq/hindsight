//! `present::palette`: contrast and distinctness of the mark colours.

use hindsight_app::present::palette::{ROLES, Rgba, Style, canvas, card, colour};
use hindsight_notation::Role;

const STYLES: [Style; 3] = [Style::Light, Style::Dark, Style::HighContrast];

/// A channel in linear light.
fn linear(c: f32) -> f64 {
    let c = f64::from(c);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The relative luminance of a colour.
fn luminance(c: Rgba) -> f64 {
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// The contrast ratio of two colours.
fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (hi, lo) = (
        luminance(a).max(luminance(b)),
        luminance(a).min(luminance(b)),
    );
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn every_role_has_contrast_of_three_to_one_against_the_canvas_in_every_style() {
    for style in STYLES {
        for role in ROLES {
            let ratio = contrast(colour(style, role), canvas(style));
            assert!(ratio >= 3.0, "{style:?} {role:?}: {ratio:.2}");
        }
    }
}

#[test]
fn every_role_has_contrast_of_three_to_one_against_the_card_of_the_details_in_every_style() {
    for style in STYLES {
        for role in ROLES {
            let ratio = contrast(colour(style, role), card(style));
            assert!(ratio >= 3.0, "{style:?} {role:?}: {ratio:.2}");
        }
    }
}

#[test]
fn the_card_is_light_in_light_and_high_contrast_and_dark_in_dark() {
    assert!(luminance(card(Style::Light)) > 0.5);
    assert!(luminance(card(Style::HighContrast)) > 0.5);
    assert!(luminance(card(Style::Dark)) < 0.1);
    assert_eq!(card(Style::Dark).a, 1.0);
}

#[test]
fn sharp_flat_early_and_late_are_four_distinct_colours_in_every_style() {
    for style in STYLES {
        let four = [Role::Sharp, Role::Flat, Role::Early, Role::Late].map(|r| colour(style, r));
        for (i, a) in four.iter().enumerate() {
            for b in &four[i + 1..] {
                assert_ne!(a, b, "{style:?}");
            }
        }
    }
}

#[test]
fn colours_are_opaque_and_in_range() {
    for style in STYLES {
        for c in ROLES
            .map(|r| colour(style, r))
            .into_iter()
            .chain([canvas(style)])
        {
            assert_eq!(c.a, 1.0);
            for v in [c.r, c.g, c.b] {
                assert!((0.0..=1.0).contains(&v));
            }
        }
    }
}

#[test]
fn the_canvas_is_light_in_light_and_high_contrast_and_dark_in_dark() {
    assert!(luminance(canvas(Style::Light)) > 0.5);
    assert!(luminance(canvas(Style::HighContrast)) > 0.5);
    assert!(luminance(canvas(Style::Dark)) < 0.1);
}

#[test]
fn high_contrast_ink_is_at_least_seven_to_one() {
    let ratio = contrast(
        colour(Style::HighContrast, Role::Ink),
        canvas(Style::HighContrast),
    );
    assert!(ratio >= 7.0, "{ratio:.2}");
}
