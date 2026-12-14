//! SC-001, FR-012 and the spec's edge cases: layout never fails, whatever the score or request.
mod support;

use hindsight_core::{ElementKind, Notation, NotationMeasure};
use hindsight_notation::{
    DEFAULT_STAFF_SPACE, LayoutRequest, MAX_STAFF_SPACE, MIN_STAFF_SPACE, MIN_WIDTH, layout,
};
use support::*;

/// SC-001: every fixture lays out at both widths, with and without reserved room, and the
/// result is well formed (at least one system when there is a measure).
#[test]
fn every_fixture_lays_out_without_panicking_at_both_widths() {
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in standard_requests() {
            let l = loaded.layout(&req);
            assert!(
                !l.systems.is_empty(),
                "{} has no systems",
                describe(&name, &req)
            );
            assert!(l.width.is_finite() && l.height.is_finite() && l.height > 0.0);
        }
    }
}

/// The attributes in force at the start of measure `index`, as the first measure of a notation
/// of its own (index 0 always carries clef, key and time).
fn single_measure(n: &Notation, index: usize, mut m: NotationMeasure) -> Notation {
    let mut clef = None;
    let mut key = None;
    let mut time = None;
    for prev in &n.measures[..=index] {
        let mut take = |a: &hindsight_core::Attributes| {
            clef = a.clef.or(clef);
            key = a.key.clone().or(key.take());
            time = a.time.or(time);
        };
        if let Some(a) = &prev.attributes {
            take(a);
        }
        // Changes inside earlier measures stay in force; those inside this one stay where they are.
        if prev.index < index {
            for mid in &prev.mid_attributes {
                take(&mid.attributes);
            }
        }
    }
    m.index = 0;
    m.attributes = Some(hindsight_core::Attributes { clef, key, time });
    m.barline_left = None;
    let mut out = n.clone();
    out.measures = vec![m];
    out
}

/// Quarter notes in a measure of `beats` / `beat_type`.
fn measure_length(beats: u32, beat_type: u32) -> f64 {
    f64::from(beats) * 4.0 / f64::from(beat_type)
}

/// FR-012: an overfull measure is spaced by its content, so it is wider than the same measure
/// cut back to the time signature. Each measure sits alone in the layout, at the largest zoom
/// and the smallest width, so the layout's width is that of its only system.
#[test]
fn overfull_measure_is_wider_than_the_same_measure_trimmed_to_the_time_signature() {
    let mut checked = 0;
    for name in ["inconsistent", "bad_measure"] {
        let loaded = notation_of(name);
        let n = &loaded.notation;
        for (i, m) in n.measures.iter().enumerate() {
            let alone = single_measure(n, i, m.clone());
            let time = alone.measures[0]
                .attributes
                .as_ref()
                .and_then(|a| a.time)
                .expect("a time signature");
            let len = measure_length(time.beats, time.beat_type);
            let mut trimmed = alone.clone();
            trimmed.measures[0]
                .elements
                .retain(|e| e.offset.to_f64() + e.duration.to_f64() <= len + 1e-9);
            if trimmed.measures[0].elements.len() == alone.measures[0].elements.len() {
                continue;
            }
            let req = LayoutRequest {
                width: MIN_WIDTH,
                staff_space: MAX_STAFF_SPACE,
                reserve_mark_room: false,
            };
            let wide = layout(&alone, &req).width;
            let narrow = layout(&trimmed, &req).width;
            assert!(
                wide > narrow,
                "{name} measure {i}: overfull measure is {wide} px wide, trimmed {narrow} px"
            );
            checked += 1;
        }
    }
    assert!(checked >= 2, "expected overfull measures, found {checked}");
}

/// `inconsistent` and the engine's `bad_measure` lay out and keep every note (FR-012).
#[test]
fn inconsistent_measures_lay_out_and_keep_every_note() {
    for name in ["inconsistent", "bad_measure"] {
        let loaded = notation_of(name);
        for req in standard_requests() {
            let l = loaded.layout(&req);
            let mut ids = entry_ids(&l);
            ids.sort();
            let mut expected = loaded.note_ids.clone();
            expected.sort();
            assert_eq!(ids, expected, "{}", describe(name, &req));
        }
    }
}

/// Zero, negative, NaN and infinite requests give the layout of the clamped request, and the
/// layout reports the clamped staff space (data-model `LayoutRequest`).
#[test]
fn invalid_widths_and_staff_spaces_are_clamped() {
    let loaded = notation_of("scale_g_major");
    let bad = [0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    for w in bad {
        let l = loaded.layout(&LayoutRequest {
            width: w,
            staff_space: DEFAULT_STAFF_SPACE,
            reserve_mark_room: false,
        });
        let expected = loaded.layout(&request(MIN_WIDTH, false));
        assert_eq!(l, expected, "width {w} is the minimum width");
        assert!(l.width.is_finite() && l.width >= MIN_WIDTH);
        assert_eq!(l.staff_space, DEFAULT_STAFF_SPACE);
    }

    for s in bad {
        let l = loaded.layout(&LayoutRequest {
            width: 500.0,
            staff_space: s,
            reserve_mark_room: true,
        });
        assert_eq!(l.staff_space, MIN_STAFF_SPACE, "staff space {s}");
        let expected = loaded.layout(&LayoutRequest {
            width: 500.0,
            staff_space: MIN_STAFF_SPACE,
            reserve_mark_room: true,
        });
        assert_eq!(l, expected, "staff space {s} is the minimum");
        assert!(l.reserve_mark_room);
    }

    let l = loaded.layout(&LayoutRequest {
        width: 500.0,
        staff_space: 1000.0,
        reserve_mark_room: false,
    });
    assert_eq!(l.staff_space, MAX_STAFF_SPACE);

    let l = loaded.layout(&LayoutRequest {
        width: 50.0,
        staff_space: 2.0,
        reserve_mark_room: false,
    });
    assert_eq!(l.staff_space, MIN_STAFF_SPACE);
    assert_eq!(l, loaded.layout(&request_at(MIN_WIDTH, MIN_STAFF_SPACE)));
}

fn request_at(width: f32, staff_space: f32) -> LayoutRequest {
    LayoutRequest {
        width,
        staff_space,
        reserve_mark_room: false,
    }
}

/// The empty measure of `rests_empty` (measure 5, no elements) is as narrow as the minimum:
/// appending it to a system adds four staff spaces plus its barline, at most five.
#[test]
fn an_empty_measure_has_the_minimum_width() {
    let loaded = notation_of("rests_empty");
    let n = &loaded.notation;
    let empty = n
        .measures
        .iter()
        .position(|m| m.elements.is_empty())
        .expect("rests_empty has an empty measure");
    assert!(empty > 0);

    let mut with = single_measure(n, empty, n.measures[empty].clone());
    let first = single_measure(n, 0, n.measures[0].clone());
    // measures 0 and the empty one, in one system, wide enough not to wrap
    let mut pair = first.clone();
    let mut second = with.measures.remove(0);
    second.index = 1;
    second.attributes = None;
    pair.measures.push(second);
    let req = request_at(10_000.0, DEFAULT_STAFF_SPACE);
    let one = layout(&first, &req);
    let two = layout(&pair, &req);
    assert_eq!(two.systems.len(), 1);
    let added = (two.width - one.width) / DEFAULT_STAFF_SPACE;
    assert!(
        (4.0..=5.0).contains(&added),
        "an empty measure adds {added} staff spaces"
    );
}

/// A passage of rests alone gives no note entries and lays out.
#[test]
fn a_rest_only_passage_gives_no_note_entries() {
    let loaded = notation_of("rests_empty");
    let mut n = loaded.notation.clone();
    for m in &mut n.measures {
        m.elements.retain(|e| e.kind == ElementKind::Rest);
    }
    assert!(
        n.measures.iter().any(|m| !m.elements.is_empty()),
        "the fixture has rests"
    );
    for req in standard_requests() {
        let l = layout(&n, &req);
        assert_eq!(l.notes().count(), 0, "{:?}", req);
        assert!(!l.systems.is_empty());
    }
}
