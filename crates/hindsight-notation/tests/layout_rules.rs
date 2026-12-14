//! Layout rules, checked on every fixture.
//!
//! Expected values come from the notation the engine returns (the written clef, key, time,
//! barlines, endings and markings) and from hand-written rules, never from the layout itself.
//! Items are told apart by the private tags of the `test-hooks` feature.
mod support;

use hindsight_core::{
    Attributes, Clef, ClefSign, EndingType, Fingering, Notation, Step, TimeSignature,
};
use hindsight_notation::{
    DEFAULT_STAFF_SPACE, Glyph, Item, Layout, LayoutRequest, Role, System, TagKind,
};
use support::*;

/// Both widths, with and without reserved room: the requests every rule must hold for.
fn requests() -> Vec<LayoutRequest> {
    standard_requests()
}

/// Runs `check` for every fixture and request, collecting every failure.
fn for_every_layout(
    mut check: impl FnMut(&str, &LayoutRequest, &Layout, &Notation) -> Vec<String>,
) {
    let mut failures = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in requests() {
            let layout = loaded.layout(&req);
            failures.extend(
                check(&name, &req, &layout, &loaded.notation)
                    .into_iter()
                    .map(|f| format!("{}: {f}", describe(&name, &req))),
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---- notation in force ----------------------------------------------------------------------

/// The attributes changing at the start of `measure`, then those inside it up to `offset`
/// quarter notes (inclusive), folded over everything before.
fn in_force(n: &Notation, measure: usize, offset: Option<f64>) -> Attributes {
    let mut cur = Attributes::default();
    let mut apply = |a: &Attributes| {
        if a.clef.is_some() {
            cur.clef = a.clef;
        }
        if a.key.is_some() {
            cur.key = a.key.clone();
        }
        if a.time.is_some() {
            cur.time = a.time;
        }
    };
    for m in &n.measures[..=measure] {
        if let Some(a) = &m.attributes {
            apply(a);
        }
        let limit = if m.index < measure {
            Some(f64::INFINITY)
        } else {
            offset
        };
        if let Some(limit) = limit {
            for mid in &m.mid_attributes {
                if mid.offset.to_f64() <= limit + 1e-9 {
                    apply(&mid.attributes);
                }
            }
        }
    }
    cur
}

/// The diatonic number of a written pitch (C0 = 0, D0 = 1, ...).
fn diatonic(step: Step, octave: i32) -> i32 {
    let s = match step {
        Step::C => 0,
        Step::D => 1,
        Step::E => 2,
        Step::F => 3,
        Step::G => 4,
        Step::A => 5,
        Step::B => 6,
    };
    7 * octave + s
}

/// The diatonic number of the bottom staff line: the clef's sign sits on its line (counted from
/// the bottom). The octave change moves the reference, so a note reads as written under the
/// clef: under treble 8vb a written G3 sits where G4 sits in a plain treble clef.
fn bottom_line(clef: &Clef) -> i32 {
    let reference = match clef.sign {
        ClefSign::G => diatonic(Step::G, 4),
        ClefSign::F => diatonic(Step::F, 3),
        ClefSign::C => diatonic(Step::C, 4),
    };
    reference + 7 * clef.octave_change - 2 * (clef.line - 1)
}

// ---- items ---------------------------------------------------------------------------------

/// The glyph of a glyph item.
fn glyph_of(item: &Item) -> Option<Glyph> {
    match item {
        Item::Glyph { glyph, .. } => Some(*glyph),
        _ => None,
    }
}

/// The text of a text item.
fn text_of(item: &Item) -> Option<&str> {
    match item {
        Item::Text { text, .. } => Some(text),
        _ => None,
    }
}

/// The left edge of an item, or infinity if it has no extent.
fn left_edge(item: &Item) -> f32 {
    item_bounds(item).map_or(f32::INFINITY, |b| b.x)
}

/// The x of the first head or rest of a system: what the system's start items must precede.
fn first_content_x(sys: &System) -> f32 {
    tagged(sys)
        .filter(|(_, t)| matches!(t.kind, TagKind::Head | TagKind::Rest))
        .map(|(i, _)| left_edge(i))
        .fold(f32::INFINITY, f32::min)
}

/// Items of `kind` left of the system's first head or rest.
fn start_items(sys: &System, kind: TagKind) -> Vec<&Item> {
    let limit = first_content_x(sys);
    tagged(sys)
        .filter(|(i, t)| t.kind == kind && left_edge(i) < limit)
        .map(|(i, _)| i)
        .collect()
}

/// The digit of a time-signature glyph.
fn digit_of(g: Glyph) -> Option<u32> {
    g.smufl_name().strip_prefix("timeSig")?.parse().ok()
}

/// The decimal digits of a number.
fn digits(n: u32) -> Vec<u32> {
    n.to_string()
        .chars()
        .map(|c| c.to_digit(10).unwrap())
        .collect()
}

/// The sorted digits of both numbers of a time signature.
fn time_digits(t: &TimeSignature) -> Vec<u32> {
    let mut d = digits(t.beats);
    d.extend(digits(t.beat_type));
    d.sort_unstable();
    d
}

// ---- rules ---------------------------------------------------------------------------------

/// The systems' measure ranges cover every measure once, in order, without empty systems.
#[test]
fn every_measure_is_in_exactly_one_system_in_order() {
    for_every_layout(|_, _, layout, n| {
        let mut next = 0;
        let mut out = Vec::new();
        for (i, s) in layout.systems.iter().enumerate() {
            if s.measures.is_empty() {
                out.push(format!("system {i} is empty"));
            }
            if s.measures.start != next {
                out.push(format!(
                    "system {i} starts at measure {}, expected {next}",
                    s.measures.start
                ));
            }
            next = s.measures.end;
        }
        if next != n.measures.len() {
            out.push(format!(
                "systems cover {next} of {} measures",
                n.measures.len()
            ));
        }
        out
    });
}

/// Clef and key at every system start, time on the first only (and where the time changes).
#[test]
fn every_system_starts_with_clef_and_key_and_the_first_also_with_the_time_signature() {
    const CLEFS: [Glyph; 4] = [Glyph::GClef, Glyph::FClef, Glyph::CClef, Glyph::GClef8vb];
    for_every_layout(|_, _, layout, n| {
        let mut out = Vec::new();
        for (i, sys) in layout.systems.iter().enumerate() {
            let start = sys.measures.start;
            let force = in_force(n, start, Some(0.0));

            // clef: a full-size clef glyph of the clef's sign
            let clefs: Vec<Glyph> = start_items(sys, TagKind::Clef)
                .into_iter()
                .filter_map(glyph_of)
                .filter(|g| CLEFS.contains(g))
                .collect();
            let want: &[Glyph] = match force.clef.map(|c| c.sign) {
                Some(ClefSign::G) => &[Glyph::GClef, Glyph::GClef8vb],
                Some(ClefSign::F) => &[Glyph::FClef],
                Some(ClefSign::C) => &[Glyph::CClef],
                None => &[],
            };
            if force.clef.is_some() && !(clefs.len() == 1 && want.contains(&clefs[0])) {
                out.push(format!(
                    "system {i}: clef glyphs {clefs:?}, expected one of {want:?}"
                ));
            }

            // key: as many sharps or flats as the key has
            let fifths = force.key.as_ref().map_or(0, |k| k.fifths);
            let keys: Vec<Glyph> = start_items(sys, TagKind::KeySig)
                .into_iter()
                .filter_map(glyph_of)
                .collect();
            let sharps = keys
                .iter()
                .filter(|g| **g == Glyph::AccidentalSharp)
                .count() as i32;
            let flats = keys.iter().filter(|g| **g == Glyph::AccidentalFlat).count() as i32;
            if (sharps, flats) != (fifths.max(0), (-fifths).max(0)) {
                out.push(format!(
                    "system {i}: key shows {sharps} sharps and {flats} flats, key has {fifths} fifths"
                ));
            }

            // time: on the first system, and at a measure that changes it
            let mut got: Vec<u32> = start_items(sys, TagKind::TimeSig)
                .into_iter()
                .filter_map(glyph_of)
                .filter_map(digit_of)
                .collect();
            got.sort_unstable();
            let own_change = n.measures[start].attributes.as_ref().and_then(|a| a.time);
            let want_time = if i == 0 {
                force.time.map(|t| time_digits(&t)).unwrap_or_default()
            } else {
                own_change.map(|t| time_digits(&t)).unwrap_or_default()
            };
            if got != want_time {
                out.push(format!(
                    "system {i}: time digits {got:?}, expected {want_time:?}"
                ));
            }
        }
        out
    });
}

/// Every system but the first carries its first measure's number as a text item; the first
/// carries none.
#[test]
fn every_system_but_the_first_carries_its_first_measure_number() {
    for_every_layout(|_, _, layout, n| {
        let mut out = Vec::new();
        for (i, sys) in layout.systems.iter().enumerate() {
            let texts: Vec<&str> = tagged(sys)
                .filter(|(_, t)| t.kind == TagKind::Text)
                .filter_map(|(it, _)| text_of(it))
                .collect();
            if i == 0 {
                if !texts.is_empty() {
                    out.push(format!("first system has text items {texts:?}"));
                }
            } else {
                let number = n.measures[sys.measures.start].number.as_str();
                if texts != [number] {
                    out.push(format!(
                        "system {i}: text items {texts:?}, expected [{number:?}]"
                    ));
                }
            }
        }
        out
    });
}

/// A clef change uses a change-size clef glyph (or the scaled `gClef8vb`),
/// and a clef change inside a measure sits between the heads before it and after it.
#[test]
fn a_clef_change_uses_a_change_glyph_at_its_offset() {
    // Expected changes in reading order: (measure, offset in quarter notes, sign, drawn mid-measure)
    fn expected_changes(n: &Notation, layout: &Layout) -> Vec<(usize, f64, ClefSign, bool)> {
        let mut v = Vec::new();
        for m in &n.measures {
            let first_of_system = layout.systems.iter().any(|s| s.measures.start == m.index);
            if let Some(c) = m.attributes.as_ref().and_then(|a| a.clef)
                && m.index > 0
                && !first_of_system
            {
                v.push((m.index, 0.0, c.sign, false));
            }
            for mid in &m.mid_attributes {
                if let Some(c) = mid.attributes.clef {
                    v.push((m.index, mid.offset.to_f64(), c.sign, true));
                }
            }
        }
        v
    }

    for_every_layout(|_, _, layout, n| {
        let mut out = Vec::new();
        // change-size clef glyphs in reading order: (system, x, glyph item)
        let mut drawn: Vec<(usize, f32, &Item)> = Vec::new();
        for (si, sys) in layout.systems.iter().enumerate() {
            for (item, tag) in tagged(sys) {
                if tag.kind != TagKind::Clef {
                    continue;
                }
                let Item::Glyph {
                    glyph, staff_space, ..
                } = item
                else {
                    continue;
                };
                let change = matches!(
                    glyph,
                    Glyph::GClefChange | Glyph::FClefChange | Glyph::CClefChange
                ) || (*glyph == Glyph::GClef8vb
                    && *staff_space < layout.staff_space * 0.99);
                if change {
                    drawn.push((si, left_edge(item), item));
                }
            }
        }
        drawn.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
        let want = expected_changes(n, layout);
        if drawn.len() != want.len() {
            out.push(format!(
                "{} change-size clefs drawn, {} clef changes written",
                drawn.len(),
                want.len()
            ));
            return out;
        }
        for ((si, _, item), (m, off, sign, mid)) in drawn.iter().zip(&want) {
            let g = glyph_of(item).unwrap();
            let ok = match sign {
                ClefSign::G => matches!(g, Glyph::GClefChange | Glyph::GClef8vb),
                ClefSign::F => g == Glyph::FClefChange,
                ClefSign::C => g == Glyph::CClefChange,
            };
            if !ok {
                out.push(format!(
                    "measure {m}: change glyph {g:?} for a {sign:?} clef"
                ));
            }
            if !layout.systems[*si].measures.contains(m) {
                out.push(format!("measure {m}: clef change drawn in system {si}"));
            }
            if *mid {
                // heads of the measure before and after the offset
                let gb = item_bounds(item).unwrap();
                let mut prev_right = f32::NEG_INFINITY;
                let mut next_left = f32::INFINITY;
                for el in &n.measures[*m].elements {
                    for h in el.heads.iter().filter(|h| !h.continuation) {
                        let Some(e) = layout.note(&h.note_id) else {
                            continue;
                        };
                        if el.offset.to_f64() < *off - 1e-9 {
                            prev_right = prev_right.max(right(&e.head));
                        } else {
                            next_left = next_left.min(e.head.x);
                        }
                    }
                }
                if !(prev_right <= gb.x + 0.01 && right(&gb) <= next_left + 0.01) {
                    out.push(format!(
                        "measure {m} offset {off}: clef change spans {:.2}..{:.2}, heads before end at {prev_right:.2}, heads after start at {next_left:.2}",
                        gb.x,
                        right(&gb)
                    ));
                }
            }
        }
        out
    });
}

/// Heads sit on the staff position of their written pitch in the clef in
/// force, so heads after a clef change move to the new clef's positions.
#[test]
fn heads_sit_at_the_staff_position_of_their_pitch_in_the_clef_in_force() {
    let mut failures = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        let n = &loaded.notation;
        let layout = loaded.layout(&request(1000.0, false));
        for m in &n.measures {
            for el in &m.elements {
                for h in el.heads.iter().filter(|h| !h.continuation) {
                    let Some(clef) = in_force(n, m.index, Some(el.offset.to_f64())).clef else {
                        continue;
                    };
                    let Some(e) = layout.note(&h.note_id) else {
                        continue;
                    };
                    let ss = layout.staff_space;
                    let steps = diatonic(h.written.step, h.written.octave) - bottom_line(&clef);
                    let top = layout.systems[e.system_index].staff_top;
                    let want = top + 4.0 * ss - steps as f32 * ss / 2.0;
                    let got = center(&e.head).y;
                    if (want - got).abs() > 0.2 * ss {
                        failures.push(format!(
                            "{name} measure {} {:?}{}: head centre y {got:.2}, expected {want:.2}",
                            m.index, h.written.step, h.written.octave
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures[..failures.len().min(30)].join("\n")
    );
}

/// Repeat barlines carry two `repeatDot`s, in the middle spaces.
#[test]
fn repeat_barlines_carry_two_repeat_dots_in_the_middle_spaces() {
    for_every_layout(|_, _, layout, n| {
        let mut out = Vec::new();
        for (i, sys) in layout.systems.iter().enumerate() {
            let repeats: usize = n.measures[sys.measures.clone()]
                .iter()
                .map(|m| {
                    usize::from(m.barline_left.as_ref().is_some_and(|b| b.repeat.is_some()))
                        + usize::from(m.barline_right.as_ref().is_some_and(|b| b.repeat.is_some()))
                })
                .sum();
            let ss = layout.staff_space;
            let (mut upper, mut lower) = (0, 0);
            let mut dots = 0;
            for it in &sys.items {
                if glyph_of(it) == Some(Glyph::RepeatDot) {
                    dots += 1;
                    let rel = (center(&item_bounds(it).unwrap()).y - sys.staff_top) / ss;
                    if (rel - 1.5).abs() < 0.2 {
                        upper += 1;
                    } else if (rel - 2.5).abs() < 0.2 {
                        lower += 1;
                    }
                }
            }
            if dots != 2 * repeats || upper != repeats || lower != repeats {
                out.push(format!(
                    "system {i}: {repeats} repeat sign(s) but {dots} dots ({upper} in space 2, {lower} in space 3)"
                ));
            }
        }
        out
    });
}

/// The text of an ending's numbers: "1." or "1, 2.".
fn ending_text(numbers: &[u32]) -> String {
    let list: Vec<String> = numbers.iter().map(u32::to_string).collect();
    format!("{}.", list.join(", "))
}

/// Straight vertical segments of an item: the hooks of an ending bracket.
fn vertical_segments(item: &Item) -> usize {
    let vertical = |a: hindsight_notation::Point, b: hindsight_notation::Point| {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() > 1e-3
    };
    match item {
        Item::Line { from, to, .. } => usize::from(vertical(*from, *to)),
        Item::Stroke { path, .. } | Item::Fill { path, .. } => {
            let mut count = 0;
            let mut last = None;
            for c in path {
                match *c {
                    hindsight_notation::PathCmd::MoveTo(p) => last = Some(p),
                    hindsight_notation::PathCmd::LineTo(p) => {
                        if last.is_some_and(|l| vertical(l, p)) {
                            count += 1;
                        }
                        last = Some(p);
                    }
                    _ => last = None,
                }
            }
            count
        }
        _ => 0,
    }
}

/// The number of vertical hooks of all ending brackets.
fn ending_hooks(layout: &Layout) -> usize {
    layout
        .systems
        .iter()
        .flat_map(tagged)
        .filter(|(_, t)| t.kind == TagKind::Ending)
        .map(|(i, _)| vertical_segments(i))
        .sum()
}

/// Each ending has a numbered bracket, open or closed as written.
#[test]
fn each_ending_has_a_numbered_bracket_open_or_closed_as_written() {
    for name in ["endings", "repeats_endings"] {
        let loaded = notation_of(name);
        let n = &loaded.notation;
        let marks: Vec<_> = n
            .measures
            .iter()
            .flat_map(|m| [&m.barline_left, &m.barline_right])
            .filter_map(|b| b.as_ref().and_then(|b| b.ending.as_ref()))
            .collect();
        let mut want: Vec<String> = marks
            .iter()
            .filter(|e| e.kind == EndingType::Start)
            .map(|e| ending_text(&e.numbers))
            .collect();
        want.sort();
        let stops = marks.iter().filter(|e| e.kind == EndingType::Stop).count();
        let opens = marks
            .iter()
            .filter(|e| e.kind == EndingType::Discontinue)
            .count();
        assert!(!want.is_empty() && stops > 0, "{name} has endings");

        for req in requests() {
            let layout = loaded.layout(&req);
            let mut got: Vec<String> = layout
                .systems
                .iter()
                .flat_map(tagged)
                .filter(|(_, t)| t.kind == TagKind::Ending)
                .filter_map(|(i, _)| text_of(i).map(str::to_string))
                .collect();
            got.sort();
            assert_eq!(got, want, "{}: ending numbers", describe(name, &req));

            // closed brackets have a hook the open ones lack: turn every closed ending open
            // (and the reverse) and count the vertical hooks
            let hooks = ending_hooks(&layout);
            let swap = |from: EndingType, to: EndingType| {
                let mut m = n.clone();
                for me in &mut m.measures {
                    for b in [&mut me.barline_left, &mut me.barline_right]
                        .into_iter()
                        .flatten()
                    {
                        if let Some(e) = &mut b.ending
                            && e.kind == from
                        {
                            e.kind = to;
                        }
                    }
                }
                hindsight_notation::layout(&m, &req)
            };
            let all_open = ending_hooks(&swap(EndingType::Stop, EndingType::Discontinue));
            assert_eq!(
                hooks as i64 - all_open as i64,
                stops as i64,
                "{}: closed endings have one more hook each than open ones",
                describe(name, &req)
            );
            if opens > 0 {
                let all_closed = ending_hooks(&swap(EndingType::Discontinue, EndingType::Stop));
                assert_eq!(
                    all_closed as i64 - hooks as i64,
                    opens as i64,
                    "{}: open endings have one hook less each than closed ones",
                    describe(name, &req)
                );
            }
        }
    }
}

/// String numerals are text `I` to `IV`, fingerings are `fingering0` to
/// `fingering4` or `stringsThumbPosition`, all above their heads.
#[test]
fn string_numerals_and_fingerings_are_drawn_above_their_heads() {
    for name in ["markings", "dense_marks", "scale_g_major"] {
        let loaded = notation_of(name);
        let n = &loaded.notation;
        let mut want_text = Vec::new();
        let mut want_glyphs = Vec::new();
        for h in n
            .measures
            .iter()
            .flat_map(|m| &m.elements)
            .flat_map(|e| &e.heads)
            .filter(|h| !h.continuation)
        {
            if let Some(s) = h.string {
                want_text.push(["I", "II", "III", "IV"][usize::from(s) - 1].to_string());
            }
            match h.fingering {
                Some(Fingering::Finger(f)) => want_glyphs.push(format!("fingering{f}")),
                Some(Fingering::Thumb) => want_glyphs.push("stringsThumbPosition".to_string()),
                None => {}
            }
        }
        want_text.sort();
        want_glyphs.sort();
        assert!(
            !want_text.is_empty() || !want_glyphs.is_empty(),
            "{name} has markings"
        );

        for req in requests() {
            let layout = loaded.layout(&req);
            let (mut got_text, mut got_glyphs) = (Vec::new(), Vec::new());
            for sys in &layout.systems {
                for (item, tag) in tagged(sys) {
                    if tag.kind != TagKind::Marking {
                        continue;
                    }
                    match item {
                        Item::Text { text, .. } => got_text.push(text.clone()),
                        Item::Glyph { glyph, .. } => {
                            got_glyphs.push(glyph.smufl_name().to_string())
                        }
                        other => panic!("{}: marking drawn as {other:?}", describe(name, &req)),
                    }
                    // above every head of its column
                    let b = item_bounds(item).unwrap();
                    let cx = center(&b).x;
                    for e in &sys.notes {
                        if e.hit.x <= cx && cx < right(&e.hit) {
                            assert!(
                                bottom(&b) <= e.head.y + 0.05 * layout.staff_space,
                                "{}: marking ends at y {:.2}, below the top of head {} at {:.2}",
                                describe(name, &req),
                                bottom(&b),
                                e.note_id,
                                e.head.y
                            );
                        }
                    }
                }
            }
            got_text.sort();
            got_glyphs.sort();
            assert_eq!(
                got_text,
                want_text,
                "{}: string numerals",
                describe(name, &req)
            );
            assert_eq!(
                got_glyphs,
                want_glyphs,
                "{}: fingerings",
                describe(name, &req)
            );
        }
    }
}

/// Dynamics, slurs, articulations, ornaments, lyrics and text change nothing.
#[test]
fn ignored_elements_do_not_change_the_layout() {
    let with = notation_of("ignored");
    let plain = notation_of("ignored_plain");
    for req in requests() {
        let a = with.layout(&req);
        let b = plain.layout(&req);
        assert!(
            a == b,
            "{}: ignored.musicxml and ignored_plain.musicxml lay out differently",
            describe("ignored", &req)
        );
    }
}

/// Notation items have the role `Ink`.
#[test]
fn every_item_role_is_ink() {
    for_every_layout(|_, _, layout, _| {
        let mut bad = 0;
        for sys in &layout.systems {
            for it in &sys.items {
                let role = match it {
                    Item::Glyph { role, .. }
                    | Item::Line { role, .. }
                    | Item::Fill { role, .. }
                    | Item::Stroke { role, .. }
                    | Item::Text { role, .. } => *role,
                };
                if role != Role::Ink {
                    bad += 1;
                }
            }
        }
        if bad > 0 {
            vec![format!("{bad} item(s) without the role Ink")]
        } else {
            vec![]
        }
    });
}

// ---- resizing and zoom ---------------------------------------------------------------------

const RESIZE_WIDTHS: [f32; 3] = [360.0, 600.0, 1000.0];
const RESIZE_SPACES: [f32; 3] = [4.0, 8.0, 16.0];

/// Runs `check` for every fixture at every resize width and staff space, with and without
/// reserved room.
fn for_every_size(mut check: impl FnMut(&str, &LayoutRequest, &Layout) -> Vec<String>) {
    let mut failures = Vec::new();
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for width in RESIZE_WIDTHS {
            for staff_space in RESIZE_SPACES {
                for reserve_mark_room in [false, true] {
                    let req = LayoutRequest {
                        width,
                        staff_space,
                        reserve_mark_room,
                    };
                    let layout = loaded.layout(&req);
                    failures.extend(check(&name, &req, &layout).into_iter().map(|f| {
                        format!(
                            "{} at {} px/space: {f}",
                            describe(&name, &req),
                            req.staff_space
                        )
                    }));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures[..failures.len().min(40)].join("\n")
    );
}

/// A system is wider than the request only when it holds one measure,
/// and the layout's width is then the widest system's.
#[test]
fn no_system_is_wider_than_the_request_unless_it_holds_one_measure() {
    for_every_size(|_, req, layout| {
        let mut out = Vec::new();
        let mut widest: f32 = 0.0;
        for (i, s) in layout.systems.iter().enumerate() {
            widest = widest.max(s.bounds.width);
            if s.bounds.width > req.width + 0.01 && s.measures.len() != 1 {
                out.push(format!(
                    "system {i} with {} measures is {:.2} px wide",
                    s.measures.len(),
                    s.bounds.width
                ));
            }
        }
        if (layout.width - widest).abs() > 0.01 {
            out.push(format!(
                "layout width {} but widest system {widest}",
                layout.width
            ));
        }
        if widest > req.width + 0.01 && layout.width <= req.width {
            out.push("layout width does not grow for an over-wide measure".into());
        }
        if layout.systems.len() > 1
            && widest <= req.width + 0.01
            && (layout.width - req.width).abs() > 0.01
        {
            out.push(format!(
                "layout width {} is not the request {} with {} systems",
                layout.width,
                req.width,
                layout.systems.len()
            ));
        }
        out
    });
}

/// Every system but the last spans the full width.
#[test]
fn every_system_but_the_last_spans_the_full_width() {
    for_every_size(|_, req, layout| {
        let mut out = Vec::new();
        let count = layout.systems.len();
        for (i, s) in layout.systems.iter().enumerate().take(count - 1) {
            if s.bounds.width < req.width - 0.01 {
                out.push(format!(
                    "system {i} is {:.2} px of {}",
                    s.bounds.width, req.width
                ));
            }
        }
        out
    });
}

/// At 360 px and the default staff space every measure of `narrow_eighths` fits one system
/// without exceeding the width.
#[test]
fn every_measure_of_narrow_eighths_fits_a_system_at_360_px() {
    let loaded = notation_of("narrow_eighths");
    for room in [false, true] {
        let req = request(360.0, room);
        assert_eq!(req.staff_space, DEFAULT_STAFF_SPACE);
        let layout = loaded.layout(&req);
        for (i, s) in layout.systems.iter().enumerate() {
            assert!(
                s.bounds.width <= 360.01,
                "{}: system {i} is {:.2} px wide",
                describe("narrow_eighths", &req),
                s.bounds.width
            );
        }
        assert!(layout.width <= 360.01);
        let covered: usize = layout.systems.iter().map(|s| s.measures.len()).sum();
        assert_eq!(covered, loaded.notation.measures.len());
    }
}

/// The same notation at a new width wraps again, with clef and key at every
/// system start.
#[test]
fn laying_out_at_a_new_width_wraps_again_with_clef_and_key_at_every_system_start() {
    let loaded = notation_of("suite_prelude");
    let wide = loaded.layout(&request(1000.0, false));
    let narrow = loaded.layout(&request(360.0, false));
    let middle = loaded.layout(&request(600.0, false));
    assert!(narrow.systems.len() > middle.systems.len());
    assert!(middle.systems.len() > wide.systems.len());
    for (what, layout) in [("1000", &wide), ("600", &middle), ("360", &narrow)] {
        for (i, sys) in layout.systems.iter().enumerate() {
            let clefs = start_items(sys, TagKind::Clef).len();
            assert_eq!(clefs, 1, "{what} px, system {i}: clef items at the start");
            let force = in_force(&loaded.notation, sys.measures.start, Some(0.0));
            let fifths = force.key.as_ref().map_or(0, |k| k.fifths);
            let keys = start_items(sys, TagKind::KeySig)
                .into_iter()
                .filter(|it| {
                    matches!(
                        glyph_of(it),
                        Some(Glyph::AccidentalSharp | Glyph::AccidentalFlat)
                    )
                })
                .count();
            assert_eq!(
                keys as i32,
                fifths.abs(),
                "{what} px, system {i}: key accidentals"
            );
        }
    }
}
