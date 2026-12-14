//! Note entries: linking, reading order, hit areas and lookups.
//!
//! Orders for `grace` and `two_voices` are written out by hand from the fixture files, as lists
//! of (measure index, voice, offset, written pitch), and turned into note ids through the
//! engine's score.
mod support;

use hindsight_core::{NoteHead, NoteKind};
use hindsight_notation::{Layout, NoteEntry, Point};
use std::collections::BTreeMap;
use support::*;

/// Runs `check` on the layout of every fixture at each plain request.
fn for_every_layout(mut check: impl FnMut(&Loaded, &hindsight_notation::LayoutRequest, &Layout)) {
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in plain_requests() {
            let layout = loaded.layout(&req);
            check(&loaded, &req, &layout);
        }
    }
}

/// The entries' note ids are the engine's, each exactly once.
#[test]
fn every_engine_note_has_exactly_one_entry_and_no_entry_names_an_unknown_note() {
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        // the notation's first heads and the score's notes agree
        let mut heads: Vec<String> = loaded
            .notation
            .measures
            .iter()
            .flat_map(|m| &m.elements)
            .flat_map(|e| &e.heads)
            .filter(|h| !h.continuation)
            .map(|h| h.note_id.clone())
            .collect();
        heads.sort();
        let mut expected = loaded.note_ids.clone();
        expected.sort();
        assert_eq!(
            heads, expected,
            "{name}: notation heads against score notes"
        );

        for req in standard_requests() {
            let layout = loaded.layout(&req);
            let mut ids = entry_ids(&layout);
            ids.sort();
            assert_eq!(ids, expected, "{}", describe(&name, &req));
        }
    }
}

/// `NoteEntry::order` counts 0, 1, 2, ... over `Layout::notes()`; each system's list is in the
/// same order.
#[test]
fn order_counts_from_zero_over_the_layouts_notes() {
    for_every_layout(|loaded, req, layout| {
        for (i, e) in layout.notes().enumerate() {
            assert_eq!(
                e.order,
                i,
                "{}: entry {}",
                describe(&loaded.name, req),
                e.note_id
            );
        }
    });
}

/// Reading order is by measure, then position in the measure, grace notes first.
#[test]
fn reading_order_follows_measure_then_offset_with_grace_notes_first() {
    for_every_layout(|loaded, req, layout| {
        let notes: BTreeMap<&str, _> = loaded.notes().iter().map(|n| (n.id.as_str(), n)).collect();
        let mut prev: Option<(usize, f64, bool)> = None;
        for e in layout.notes() {
            let n = notes[e.note_id.as_str()];
            let key = (
                n.measure_index,
                n.offset.to_f64(),
                n.kind != NoteKind::Grace,
            );
            if let Some(p) = prev {
                assert!(
                    p <= key,
                    "{}: {} comes after a later note in reading order",
                    describe(&loaded.name, req),
                    e.note_id
                );
            }
            prev = Some(key);
        }
    });
}

/// `Layout::note` finds every entry, and each entry's measure and system indexes are right.
#[test]
fn note_finds_every_entry_and_indexes_match_the_measure_and_system() {
    for_every_layout(|loaded, req, layout| {
        let what = describe(&loaded.name, req);
        let notes: BTreeMap<&str, _> = loaded.notes().iter().map(|n| (n.id.as_str(), n)).collect();
        for (si, sys) in layout.systems.iter().enumerate() {
            for e in &sys.notes {
                assert_eq!(e.system_index, si, "{what}: {}", e.note_id);
                assert!(
                    sys.measures.contains(&e.measure_index),
                    "{what}: {} is in measure {} but system {si} holds {:?}",
                    e.note_id,
                    e.measure_index,
                    sys.measures
                );
                assert_eq!(
                    e.measure_index,
                    notes[e.note_id.as_str()].measure_index,
                    "{what}: {}",
                    e.note_id
                );
                assert_eq!(layout.note(&e.note_id), Some(e), "{what}: {}", e.note_id);
            }
        }
        assert_eq!(layout.note("no-such-note"), None);
        assert_eq!(layout.note(""), None);
    });
}

/// A hit area contains its head, and no two hit areas overlap.
#[test]
fn every_hit_contains_its_head_and_no_two_hit_areas_overlap() {
    for_every_layout(|loaded, req, layout| {
        let what = describe(&loaded.name, req);
        for sys in &layout.systems {
            for e in &sys.notes {
                assert!(
                    rect_contains_rect(&e.hit, &e.head, 0.001),
                    "{what}: hit of {} does not contain its head: {:?} {:?}",
                    e.note_id,
                    e.hit,
                    e.head
                );
            }
            for (i, a) in sys.notes.iter().enumerate() {
                for b in &sys.notes[i + 1..] {
                    assert!(
                        !rects_overlap(&a.hit, &b.hit, 0.01),
                        "{what}: hit areas of {} and {} overlap",
                        a.note_id,
                        b.note_id
                    );
                }
            }
        }
    });
}

/// A point.
fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// `r` shrunk by `d` on every side.
fn shrunk(r: &hindsight_notation::Rect, d: f32) -> hindsight_notation::Rect {
    grow(r, -d)
}

/// `note_at` finds a note at its head's centre and anywhere else inside
/// its hit area, and nothing outside every system.
#[test]
fn note_at_returns_the_note_for_a_head_and_for_a_point_in_its_hit_area() {
    for_every_layout(|loaded, req, layout| {
        let what = describe(&loaded.name, req);
        let mut between = 0;
        for sys in &layout.systems {
            for e in &sys.notes {
                let got = layout.note_at(center(&e.head)).map(|n| n.note_id.as_str());
                assert_eq!(
                    got,
                    Some(e.note_id.as_str()),
                    "{what}: centre of {}",
                    e.note_id
                );
                // inside the hit area, above the head when there is room
                if e.head.y - e.hit.y > 1.0 {
                    let p = point(center(&e.head).x, e.hit.y + (e.head.y - e.hit.y) / 2.0);
                    let got = layout.note_at(p).map(|n| n.note_id.as_str());
                    assert_eq!(got, Some(e.note_id.as_str()), "{what}: above {}", e.note_id);
                }
            }
            // halfway between neighbouring heads, where one hit area holds the point
            for pair in sys.notes.windows(2) {
                let (a, b) = (center(&pair[0].head), center(&pair[1].head));
                // A little towards the left head: evenly spaced notes put the exact midpoint on the edge
                // shared by two hit areas.
                let mid = point(a.x + (b.x - a.x) * 0.49, a.y + (b.y - a.y) * 0.49);
                let holders: Vec<&NoteEntry> = sys
                    .notes
                    .iter()
                    .filter(|e| shrunk(&e.hit, 0.01).contains(mid))
                    .collect();
                if let [only] = holders[..] {
                    between += 1;
                    let got = layout.note_at(mid).map(|n| n.note_id.as_str());
                    assert_eq!(
                        got,
                        Some(only.note_id.as_str()),
                        "{what}: between {} and {}",
                        pair[0].note_id,
                        pair[1].note_id
                    );
                }
            }
        }
        if layout.notes().count() > 1 {
            assert!(
                between > 0,
                "{what}: no point between heads inside a hit area"
            );
        }

        // outside every system
        let outside = [
            point(-50.0, -50.0),
            point(layout.width + 50.0, layout.height + 50.0),
            point(10.0, layout.height + 50.0),
            point(10.0, -50.0),
        ];
        for p in outside {
            assert_eq!(layout.note_at(p), None, "{what}: {p:?}");
        }
        for (i, sys) in layout.systems.iter().enumerate() {
            let mid_y = sys.bounds.y + sys.bounds.height / 2.0;
            assert_eq!(
                layout.note_at(point(sys.bounds.x - 5.0, mid_y)),
                None,
                "{what}: left of system {i}"
            );
            assert_eq!(
                layout.note_at(point(right(&sys.bounds) + 5.0, mid_y)),
                None,
                "{what}: right of system {i}"
            );
            if let Some(next) = layout.systems.get(i + 1) {
                let gap = next.bounds.y - bottom(&sys.bounds);
                if gap > 1.0 {
                    let y = bottom(&sys.bounds) + gap / 2.0;
                    assert_eq!(
                        layout.note_at(point(sys.bounds.x + 20.0, y)),
                        None,
                        "{what}: gap after system {i}"
                    );
                }
            }
        }
    });
}

// ---- ties ----------------------------------------------------------------------------------

/// A tied note's entry is at its first head, including across a system break.
#[test]
fn a_tied_note_has_its_entry_at_its_first_head_across_barlines_and_system_breaks() {
    for name in ["ties", "special_notes"] {
        let loaded = notation_of(name);
        let n = &loaded.notation;
        // first head of each chain: measure; continuation heads: measures
        let mut first: BTreeMap<&str, usize> = BTreeMap::new();
        let mut later: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for m in &n.measures {
            for h in m.elements.iter().flat_map(|e| &e.heads) {
                if h.continuation {
                    later.entry(h.note_id.as_str()).or_default().push(m.index);
                } else {
                    first.insert(h.note_id.as_str(), m.index);
                }
            }
        }
        assert!(!later.is_empty(), "{name} has tied notes");
        for req in plain_requests() {
            let layout = loaded.layout(&req);
            let system_of = |m: usize| {
                layout
                    .systems
                    .iter()
                    .position(|s| s.measures.contains(&m))
                    .unwrap()
            };
            let mut crossing = 0;
            for (id, rest) in &later {
                let e = layout
                    .note(id)
                    .unwrap_or_else(|| panic!("{}: no entry for {id}", describe(name, &req)));
                assert_eq!(e.measure_index, first[id], "{}: {id}", describe(name, &req));
                assert_eq!(e.system_index, system_of(first[id]));
                if rest.iter().any(|&m| system_of(m) != e.system_index) {
                    crossing += 1;
                }
            }
            if name == "ties" && req.width == 360.0 {
                assert!(
                    crossing > 0,
                    "ties has no tie across a system break at 360 px"
                );
            }
            // no entry for a continuation head: one entry per chain
            assert_eq!(layout.notes().count(), loaded.note_ids.len());
        }
    }
}

// ---- double stops --------------------------------------------------------------------------

/// A key that orders heads by sounding pitch, then by written step.
fn pitch_key(h: &NoteHead) -> (i32, i32) {
    let w = h.written;
    let step = w.step.semitone();
    (12 * w.octave + step + w.alter, 7 * w.octave + w.step as i32)
}

/// The heads of a chord are ordered from the lowest pitch to the highest.
#[test]
fn double_stop_heads_are_ordered_low_to_high() {
    for name in ["double_stops", "core-double_stops", "two_voices"] {
        let loaded = notation_of(name);
        let mut chords = 0;
        for req in plain_requests() {
            let layout = loaded.layout(&req);
            for m in &loaded.notation.measures {
                for el in m.elements.iter().filter(|e| e.heads.len() > 1) {
                    let mut heads: Vec<&NoteHead> =
                        el.heads.iter().filter(|h| !h.continuation).collect();
                    heads.sort_by_key(|h| pitch_key(h));
                    let entries: Vec<&NoteEntry> = heads
                        .iter()
                        .map(|h| layout.note(&h.note_id).expect("entry"))
                        .collect();
                    for pair in entries.windows(2) {
                        assert!(
                            pair[0].order < pair[1].order,
                            "{}: chord in measure {}: {} is not before {}",
                            describe(name, &req),
                            m.index,
                            pair[0].note_id,
                            pair[1].note_id
                        );
                        // lower pitch, lower on the staff (larger y), unless the clef changes
                        assert!(
                            pair[0].head.y >= pair[1].head.y - 0.01,
                            "{}: chord in measure {}: heads not low to high",
                            describe(name, &req),
                            m.index
                        );
                    }
                    chords += 1;
                }
            }
        }
        assert!(chords > 0, "{name} has chords");
    }
}

// ---- hand-written reading orders -----------------------------------------------------------

/// (measure index, voice, offset n/d in quarter notes, written pitch, grace)
type Spec = (usize, &'static str, (i64, i64), &'static str, bool);

/// Asserts that the fixture's entries come in exactly the `expected` order, each note once.
fn assert_order(name: &str, expected: &[Spec]) {
    let loaded = notation_of(name);
    let want: Vec<String> = expected
        .iter()
        .map(|&(m, v, off, pitch, grace)| loaded.id_of(m, v, off, pitch, grace))
        .collect();
    let mut sorted = want.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        want.len(),
        "{name}: expectation repeats a note"
    );
    assert_eq!(
        want.len(),
        loaded.note_ids.len(),
        "{name}: expectation lists every note"
    );
    for req in plain_requests() {
        let layout = loaded.layout(&req);
        let got = entry_ids(&layout);
        assert_eq!(got, want, "{}: reading order", describe(name, &req));
    }
}

/// `grace.musicxml` (one voice): grace notes before the note they precede, several in
/// document order, a chord low to high, a grace note inside a beamed run and after a rest.
#[test]
fn grace_notes_come_before_their_main_note_in_reading_order() {
    let g = |m, off, p| (m, "1", off, p, true);
    let n = |m, off, p| (m, "1", off, p, false);
    let expected: Vec<Spec> = vec![
        // measure 1: slashed grace D3 before C3
        g(0, (0, 1), "D3"),
        n(0, (0, 1), "C3"),
        n(0, (1, 1), "E3"),
        n(0, (2, 1), "F3"),
        n(0, (3, 1), "G3"),
        // measure 2: the same without slash
        g(1, (0, 1), "D3"),
        n(1, (0, 1), "C3"),
        n(1, (1, 1), "E3"),
        n(1, (2, 1), "F3"),
        n(1, (3, 1), "G3"),
        // measure 3: three beamed graces B2 C3 D3 before E3
        g(2, (0, 1), "B2"),
        g(2, (0, 1), "C3"),
        g(2, (0, 1), "D3"),
        n(2, (0, 1), "E3"),
        n(2, (1, 1), "F3"),
        n(2, (2, 1), "G3"),
        n(2, (3, 1), "A3"),
        // measure 4: two graces before C3, two before F3
        g(3, (0, 1), "D3"),
        g(3, (0, 1), "E3"),
        n(3, (0, 1), "C3"),
        g(3, (2, 1), "G3"),
        g(3, (2, 1), "A3"),
        n(3, (2, 1), "F3"),
        // measure 5: a grace with an accidental before a chord C3 G3 E4
        g(4, (0, 1), "F#3"),
        n(4, (0, 1), "C3"),
        n(4, (0, 1), "G3"),
        n(4, (0, 1), "E4"),
        n(4, (1, 1), "D3"),
        n(4, (2, 1), "E3"),
        n(4, (3, 1), "F3"),
        // measure 6: four beamed graces before D3, then G2
        g(5, (0, 1), "C#3"),
        g(5, (0, 1), "D3"),
        g(5, (0, 1), "E3"),
        g(5, (0, 1), "F3"),
        n(5, (0, 1), "D3"),
        n(5, (2, 1), "G2"),
        // measure 7: a grace on the second eighth, and one after a quarter rest
        n(6, (0, 1), "C3"),
        g(6, (1, 2), "E3"),
        n(6, (1, 2), "D3"),
        n(6, (1, 1), "E3"),
        n(6, (3, 2), "F3"),
        g(6, (3, 1), "G3"),
        n(6, (3, 1), "A3"),
        // measure 8
        n(7, (0, 1), "G3"),
    ];
    assert_order("grace", &expected);
}

/// `two_voices.musicxml`: at a shared offset voice 1 (first to appear) comes before
/// voice 2, a chord goes low to high, and rests and whole-measure rests have no entries.
#[test]
fn two_voices_are_ordered_by_offset_then_voice() {
    let a = |m, off, p| (m, "1", off, p, false);
    let b = |m, off, p| (m, "2", off, p, false);
    let expected: Vec<Spec> = vec![
        // measure 1: voice 1 quarters, voice 2 halves
        a(0, (0, 1), "A3"),
        b(0, (0, 1), "C3"),
        a(0, (1, 1), "B3"),
        a(0, (2, 1), "C4"),
        b(0, (2, 1), "E3"),
        a(0, (3, 1), "B3"),
        // measure 2: explicit stems up and down
        a(1, (0, 1), "E4"),
        b(1, (0, 1), "A2"),
        a(1, (1, 1), "D4"),
        b(1, (1, 1), "G2"),
        a(1, (2, 1), "C4"),
        b(1, (2, 1), "F2"),
        a(1, (3, 1), "D4"),
        b(1, (3, 1), "G2"),
        // measure 3: a unison C4 at the start, a second D4 against C3 on beat 2 ...
        a(2, (0, 1), "C4"),
        b(2, (0, 1), "C4"),
        a(2, (1, 1), "D4"),
        b(2, (1, 1), "C3"),
        a(2, (2, 1), "E4"),
        b(2, (2, 1), "D4"),
        a(2, (3, 1), "F4"),
        b(2, (3, 1), "E3"),
        // measure 4: rests at the same offset, then a half against a half
        a(3, (0, 1), "C4"),
        b(3, (0, 1), "C3"),
        a(3, (2, 1), "E4"),
        b(3, (2, 1), "G2"),
        // measure 5: voice 2 holds a whole-measure rest
        a(4, (0, 1), "E4"),
        a(4, (1, 1), "D4"),
        a(4, (2, 1), "C4"),
        a(4, (3, 1), "B3"),
        // measure 6: voice 1 holds a whole-measure rest
        b(5, (0, 1), "C3"),
        b(5, (1, 1), "D3"),
        b(5, (2, 1), "E3"),
        b(5, (3, 1), "F3"),
        // measure 7: beamed eighths against quarters
        a(6, (0, 1), "E4"),
        b(6, (0, 1), "C3"),
        a(6, (1, 2), "F4"),
        a(6, (1, 1), "G4"),
        b(6, (1, 1), "G2"),
        a(6, (3, 2), "F4"),
        a(6, (2, 1), "E4"),
        b(6, (2, 1), "C3"),
        a(6, (5, 2), "D4"),
        a(6, (3, 1), "C4"),
        b(6, (3, 1), "E3"),
        a(6, (7, 2), "D4"),
        // measure 8: dotted rhythms
        a(7, (0, 1), "A3"),
        b(7, (0, 1), "C3"),
        a(7, (3, 2), "G3"),
        a(7, (2, 1), "F3"),
        b(7, (3, 1), "D3"),
        // measure 9: chords low to high
        a(8, (0, 1), "E3"),
        a(8, (0, 1), "A3"),
        a(8, (0, 1), "C4"),
        b(8, (0, 1), "A2"),
        a(8, (1, 1), "D3"),
        a(8, (1, 1), "G3"),
        a(8, (1, 1), "B3"),
        a(8, (2, 1), "C4"),
        b(8, (2, 1), "G2"),
        // measure 10: rests of both voices have no entries
        b(9, (0, 1), "C3"),
        a(9, (2, 1), "E4"),
    ];
    assert_order("two_voices", &expected);
}
