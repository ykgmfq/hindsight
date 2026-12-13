//! US1: note normalisation (FR-011, FR-015) against `special_notes.musicxml`.
//!
//! The score is written up a major second (`<transpose>` diatonic 1, chromatic 2): written A2
//! sounds as B2. Divisions are 2 in measures 1-3 and 3 in measure 4.
mod support;

use hindsight_core::*;
use support::*;

/// The note with the given id.
fn find<'a>(notes: &'a [ScoreNote], id: &str) -> &'a ScoreNote {
    notes.iter().find(|n| n.id == id).unwrap_or_else(|| {
        panic!(
            "no note {id}; have {:?}",
            notes.iter().map(|n| &n.id).collect::<Vec<_>>()
        )
    })
}

/// The notes of `special_notes.musicxml`.
fn special() -> Vec<ScoreNote> {
    let engine = test_engine();
    import_full(&engine, "special_notes.musicxml")
        .notes
        .unwrap()
}

#[test]
fn ties_are_merged_into_one_sounding_note_and_transposition_is_applied() {
    let notes = special();
    let m1: Vec<_> = notes.iter().filter(|n| n.measure_index == 0).collect();
    assert_eq!(m1.len(), 2, "A2 half + A2 quarter tied, then B2");
    let tied = find(&notes, "m1-v1-n1");
    assert_eq!(tied.pitch.name, "B2", "written A2 sounds B2");
    assert_eq!(tied.pitch.midi, 47);
    assert_eq!(
        (tied.pitch.step, tied.pitch.alter, tied.pitch.octave),
        (Step::B, 0, 2)
    );
    assert_eq!(tied.offset, Rational::new(0, 1));
    assert_eq!(tied.duration, Rational::new(3, 1));
    let next = find(&notes, "m1-v1-n2");
    assert_eq!(
        next.pitch.name, "C#3",
        "written B2 sounds C#3 and keeps its spelling"
    );
    assert_eq!((next.pitch.step, next.pitch.alter), (Step::C, 1));
    assert_eq!(next.pitch.midi, 49);
    assert_eq!(next.offset, Rational::new(3, 1));
    assert_eq!(next.duration, Rational::new(1, 1));
    assert_eq!(tied.kind, NoteKind::Single);
}

#[test]
fn chord_members_are_simultaneous_and_grace_notes_are_grace() {
    let notes = special();
    let chord: Vec<_> = notes
        .iter()
        .filter(|n| n.kind == NoteKind::Simultaneous)
        .collect();
    assert_eq!(chord.len(), 2);
    assert!(chord.iter().all(|n| n.measure_index == 1
        && n.offset == Rational::new(0, 1)
        && n.duration == Rational::new(2, 1)));
    let names: Vec<_> = chord.iter().map(|n| n.pitch.name.as_str()).collect();
    assert!(names.contains(&"E3") && names.contains(&"B3"), "{names:?}");
    let graces: Vec<_> = notes.iter().filter(|n| n.kind == NoteKind::Grace).collect();
    assert_eq!(graces.len(), 1);
    assert_eq!(graces[0].pitch.name, "F#3");
    assert_eq!(graces[0].duration, Rational::new(0, 1));
    assert_eq!(graces[0].offset, Rational::new(2, 1));
    let after = notes
        .iter()
        .find(|n| n.measure_index == 1 && n.kind == NoteKind::Single)
        .unwrap();
    assert_eq!(after.pitch.name, "F#3");
    assert_eq!(after.offset, Rational::new(2, 1));
    let ids: std::collections::HashSet<_> = notes.iter().map(|n| n.id.clone()).collect();
    assert_eq!(ids.len(), notes.len(), "ids are unique within the score");
}

#[test]
fn trills_and_harmonics_are_aligned_but_never_measured() {
    let notes = special();
    let m3: Vec<_> = notes.iter().filter(|n| n.measure_index == 2).collect();
    assert_eq!(m3.len(), 2);
    assert_eq!(
        m3[0].measure_excluded_reason,
        Some(ExcludedReason::Ornament)
    );
    assert_eq!(
        m3[1].measure_excluded_reason,
        Some(ExcludedReason::Harmonic)
    );
    assert_eq!(m3[1].pitch.name, "B3");
    assert!(
        m3[1].string.is_none(),
        "a harmonic marking is not a string marking"
    );
    assert!(
        notes
            .iter()
            .filter(|n| n.measure_index != 2)
            .all(|n| n.measure_excluded_reason.is_none())
    );
}

#[test]
fn rationals_are_exact_across_the_tuplet_and_the_divisions_change() {
    let notes = special();
    let m4: Vec<_> = notes.iter().filter(|n| n.measure_index == 3).collect();
    assert_eq!(m4.len(), 6);
    let third = Rational::new(1, 3);
    assert_eq!(m4[0].offset, Rational::new(0, 1));
    assert_eq!(m4[1].offset, third);
    assert_eq!(m4[2].offset, Rational::new(2, 3));
    assert!(m4[..3].iter().all(|n| n.duration == third));
    assert_eq!(m4[3].offset, Rational::new(1, 1));
    assert_eq!(m4[4].offset, Rational::new(2, 1));
    assert_eq!(m4[5].offset, Rational::new(3, 1));
    assert!(m4[3..].iter().all(|n| n.duration == Rational::new(1, 1)));
    assert_eq!(m4[0].subdivision, Subdivision::Beat);
    assert_eq!(m4[1].subdivision, Subdivision::Third);
    assert_eq!(m4[2].subdivision, Subdivision::TwoThirds);
    assert!(m4[3..].iter().all(|n| n.subdivision == Subdivision::Beat));
    // The measure still adds up, so the score is consistent.
    let engine = test_engine();
    let s = import_hand(&engine, "special_notes.musicxml");
    assert!(s.consistency.consistent, "{:?}", s.consistency.issues);
}

#[test]
fn string_fingering_and_position_come_from_the_markings_only() {
    let notes = special();
    let tied = find(&notes, "m1-v1-n1");
    assert_eq!(tied.string, Some(3));
    assert_eq!(tied.fingering, Some(Fingering::Finger(1)));
    // B2 is 4 semitones above the open G string (G2): closed hand, finger 1 => x = 4 => II-ext.
    assert_eq!(tied.position.as_deref(), Some("II-ext"));
    let open_d = notes.iter().find(|n| n.string == Some(2)).unwrap();
    assert_eq!(open_d.fingering, Some(Fingering::Finger(0)));
    assert_eq!(open_d.position.as_deref(), Some("open"));
    let open_a = notes.iter().find(|n| n.string == Some(1)).unwrap();
    assert_eq!(open_a.position.as_deref(), Some("open"));
    // Unmarked notes get nothing, even though a position could be guessed.
    let unmarked = find(&notes, "m1-v1-n2");
    assert!(
        unmarked.string.is_none() && unmarked.fingering.is_none() && unmarked.position.is_none()
    );
}

#[test]
fn scale_markings_are_carried_to_the_notes() {
    let engine = test_engine();
    let notes = import_full(&engine, "scale_g_major.musicxml")
        .notes
        .unwrap();
    assert_eq!(notes[0].pitch.name, "G2");
    assert_eq!(
        (notes[0].string, notes[0].fingering),
        (Some(3), Some(Fingering::Finger(0)))
    );
    assert_eq!(notes[0].position.as_deref(), Some("open"));
    // A2 on the G string with finger 1: 2 semitones above the open string => x = 2 => I.
    assert_eq!(notes[1].pitch.name, "A2");
    assert_eq!(notes[1].position.as_deref(), Some("I"));
    // F#3 on the D string with finger 3: 4 semitones above open D (D3=50, F#3=54), so
    // x = 4 - 2 = 2, which is I.
    assert_eq!(notes[6].pitch.name, "F#3");
    assert_eq!(notes[6].position.as_deref(), Some("I"));
    assert!(notes[20].string.is_none() && notes[20].position.is_none());
    assert!(
        notes.iter().all(|n| n.subdivision == Subdivision::Beat),
        "quarters on the beat"
    );
    assert_eq!(notes[63].id, "m16-v1-n4");
}
