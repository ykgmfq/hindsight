//! Reference images: every fixture's SVG compared byte for byte with a reviewed golden.
//!
//! A new or changed golden is blessed as the failure message describes, and its SVG reviewed in
//! a browser before it is committed; a missing golden fails.
mod support;

use hindsight_notation::{SvgOptions, draw_marks, svg};
use support::*;

/// Fixtures that have mark goldens.
const MARK_FIXTURES: [&str; 3] = ["dense_marks", "double_stops", "endings"];

#[test]
fn every_fixture_matches_its_golden_at_360_and_1000_px() {
    let mut results = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for w in WIDTHS {
            let layout = loaded.layout(&request(w, false));
            let out = svg(&layout, None, &SvgOptions::default());
            results.push(check_golden(&format!("{name}-{w}"), &out));
        }
    }
    assert_all_ok("goldens without reserved room", results);
}

#[test]
fn every_fixture_matches_its_golden_with_reserved_room() {
    let mut results = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for w in WIDTHS {
            let layout = loaded.layout(&request(w, true));
            let out = svg(&layout, None, &SvgOptions::default());
            results.push(check_golden(&format!("{name}-{w}-room"), &out));
        }
    }
    assert_all_ok("goldens with reserved room", results);
}

#[test]
fn every_mark_kind_at_every_tier_matches_its_golden() {
    let mut results = Vec::new();
    for name in MARK_FIXTURES {
        let loaded = notation_of(name);
        for w in WIDTHS {
            let layout = loaded.layout(&request(w, true));
            for n in 1..=4u8 {
                let marks = marks_every_kind(&layout, tier(n), false);
                let layer = draw_marks(&layout, &marks);
                let out = svg(&layout, Some(&layer), &SvgOptions::default());
                results.push(check_golden(&format!("{name}-{w}-marks-tier{n}"), &out));
            }
        }
    }
    assert_all_ok("mark goldens", results);
}

#[test]
fn jump_arrows_clear_of_ending_brackets_match_their_golden() {
    let loaded = notation_of("endings");
    let layout = loaded.layout(&request(1000.0, true));
    let marks = marks_every_kind(&layout, tier(4), true);
    let layer = draw_marks(&layout, &marks);
    let out = svg(&layout, Some(&layer), &SvgOptions::default());
    assert_golden("endings-1000-marks-jumps", &out);
    let grey = SvgOptions {
        greyscale: true,
        show_text_frames: false,
    };
    assert_golden(
        "endings-1000-marks-jumps-grey",
        &svg(&layout, Some(&layer), &grey),
    );
}

#[test]
fn greyscale_mark_goldens_show_every_kind_and_tier_on_dense_marks() {
    let loaded = notation_of("dense_marks");
    let layout = loaded.layout(&request(1000.0, true));
    let options = SvgOptions {
        greyscale: true,
        show_text_frames: false,
    };
    let mut results = Vec::new();
    for n in 1..=4u8 {
        let marks = marks_every_kind(&layout, tier(n), false);
        let layer = draw_marks(&layout, &marks);
        let out = svg(&layout, Some(&layer), &options);
        results.push(check_golden(
            &format!("dense_marks-1000-grey-tier{n}"),
            &out,
        ));
    }
    assert_all_ok("greyscale goldens", results);
}

#[test]
fn text_frames_golden_shows_a_long_jump_label_on_endings() {
    use hindsight_notation::{JumpEnd, Mark, Role};
    let loaded = notation_of("endings");
    let layout = loaded.layout(&request(1000.0, true));
    let marks = vec![
        Mark::Jump {
            from: JumpEnd::Measure(2),
            to: JumpEnd::Measure(0),
            label: "Zurueck zum Anfang und dann weiter bis zum Schluss".into(),
            role: Role::Attention,
        },
        Mark::Jump {
            from: JumpEnd::Measure(7),
            to: JumpEnd::Measure(10),
            label: "al coda".into(),
            role: Role::Late,
        },
    ];
    let layer = draw_marks(&layout, &marks);
    let options = SvgOptions {
        greyscale: false,
        show_text_frames: true,
    };
    let out = svg(&layout, Some(&layer), &options);
    assert_golden("endings-1000-textframes", &out);
}
