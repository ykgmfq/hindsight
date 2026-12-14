//! No two drawn items overlap except where joined by design (FR-008, FR-019, SC-006).
mod support;

use hindsight_notation::check::overlaps;
use hindsight_notation::draw_marks;
use support::*;

/// FR-008: the notation alone, at both widths, without reserved room.
#[test]
fn notation_items_do_not_overlap_in_any_fixture() {
    let mut failures = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in plain_requests() {
            let layout = loaded.layout(&req);
            let found = overlaps(&layout, None);
            if !found.is_empty() {
                failures.push(format!(
                    "{}: {} overlap(s), first {:?}",
                    describe(&name, &req),
                    found.len(),
                    found[0]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// FR-008: reserved room changes spacing, not the absence of overlaps.
#[test]
fn notation_items_do_not_overlap_with_reserved_room() {
    let mut failures = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for w in WIDTHS {
            let req = request(w, true);
            let found = overlaps(&loaded.layout(&req), None);
            if !found.is_empty() {
                failures.push(format!(
                    "{}: {} overlap(s), first {:?}",
                    describe(&name, &req),
                    found.len(),
                    found[0]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// FR-019, SC-006: an above, below and head mark on every note, "+" after every fourth note and
/// two jumps per system, at every tier, with reserved room.
#[test]
fn marks_do_not_overlap_the_notation_or_each_other_and_never_overflow() {
    let fixtures = [
        "dense_marks",
        "double_stops",
        "ledger_lines",
        "markings",
        "endings",
    ];
    let mut failures = Vec::new();
    for name in fixtures {
        let loaded = notation_of(name);
        for w in WIDTHS {
            let req = request(w, true);
            let layout = loaded.layout(&req);
            for n in 1..=4u8 {
                let marks = marks_every_kind(&layout, tier(n), true);
                let layer = draw_marks(&layout, &marks);
                let what = format!("{} tier {n}", describe(name, &req));
                if layer.overflowed != 0 {
                    failures.push(format!("{what}: {} mark(s) overflowed", layer.overflowed));
                }
                if layer.skipped != 0 {
                    failures.push(format!("{what}: {} mark(s) skipped", layer.skipped));
                }
                let found = overlaps(&layout, Some(&layer));
                if !found.is_empty() {
                    failures.push(format!(
                        "{what}: {} overlap(s), first {:?}",
                        found.len(),
                        found[0]
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
