//! Section derivation (ADR 0009): rehearsal marks, bold section titles and double barlines.

use super::model::{Measure, ScoreNote, Section, SectionSource};
use super::musicxml::MeasureMarks;

/// True for a double or final barline style.
fn is_double(style: Option<&str>) -> bool {
    matches!(
        style,
        Some("light-light" | "light-heavy" | "heavy-light" | "heavy-heavy")
    )
}

/// A double barline ends a section. Barlines that carry a repeat sign do not.
fn double_barline_before(measures: &[Measure], i: usize) -> bool {
    let after = |m: &Measure| {
        m.barline_right
            .as_ref()
            .is_some_and(|b| b.repeat.is_none() && is_double(b.style.as_deref()))
    };
    let before = |m: &Measure| {
        m.barline_left
            .as_ref()
            .is_some_and(|b| b.repeat.is_none() && is_double(b.style.as_deref()))
    };
    i > 0 && (after(&measures[i - 1]) || before(&measures[i]))
}

/// The default label of a section made of measures `first` to `last`.
fn range_label(measures: &[Measure], first: usize, last: usize) -> String {
    if first == last {
        format!("m. {}", measures[first].number)
    } else {
        format!("mm. {}–{}", measures[first].number, measures[last].number)
    }
}

/// Derive the sections. There is always at least one.
pub(crate) fn derive(measures: &[Measure], marks: &[MeasureMarks]) -> Vec<Section> {
    let n = measures.len();
    // (start index, label if any, source)
    let mut starts: Vec<(usize, Option<String>, SectionSource)> = Vec::new();
    for (i, m) in marks.iter().enumerate().take(n) {
        if let Some(r) = &m.rehearsal {
            starts.push((i, Some(r.clone()), SectionSource::RehearsalMark));
        } else if let Some(t) = &m.title {
            starts.push((i, Some(t.clone()), SectionSource::Title));
        } else if double_barline_before(measures, i) {
            starts.push((i, None, SectionSource::DoubleBarline));
        }
    }
    if starts.first().is_none_or(|(i, _, _)| *i != 0) {
        starts.insert(0, (0, None, SectionSource::WholePiece));
    }
    let whole = starts.len() == 1 && starts[0].2 == SectionSource::WholePiece;
    starts
        .iter()
        .enumerate()
        .map(|(k, (first, label, source))| {
            let last = starts.get(k + 1).map(|s| s.0 - 1).unwrap_or(n - 1);
            let label = match label {
                Some(l) => l.clone(),
                None if whole => "Whole piece".to_string(),
                None => range_label(measures, *first, last),
            };
            Section {
                id: format!("s{}", k + 1),
                label,
                source: *source,
                first_measure_index: *first,
                last_measure_index: last,
            }
        })
        .collect()
}

/// Write each section id onto its measures and notes.
pub(crate) fn assign(measures: &mut [Measure], notes: &mut [ScoreNote], sections: &[Section]) {
    for m in measures.iter_mut() {
        if let Some(s) = sections
            .iter()
            .find(|s| s.first_measure_index <= m.index && m.index <= s.last_measure_index)
        {
            m.section_id = s.id.clone();
        }
    }
    for n in notes.iter_mut() {
        n.section_id = measures[n.measure_index].section_id.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::model::{Barline, TimeSignature};
    use crate::types::Rational;

    /// A 4/4 measure.
    fn measure(index: usize) -> Measure {
        Measure {
            index,
            number: (index + 1).to_string(),
            time_signature: TimeSignature {
                beats: 4,
                beat_type: 4,
            },
            expected_length: Rational::new(4, 1),
            actual_length: Rational::new(4, 1),
            implicit: false,
            barline_left: None,
            barline_right: None,
            jumps: vec![],
            section_id: String::new(),
        }
    }

    /// `n` measures without marks.
    fn marks(n: usize) -> Vec<MeasureMarks> {
        vec![MeasureMarks::default(); n]
    }

    #[test]
    fn no_marks_is_one_whole_piece() {
        let ms: Vec<_> = (0..4).map(measure).collect();
        let s = derive(&ms, &marks(4));
        assert_eq!(s.len(), 1);
        assert_eq!(
            (s[0].label.as_str(), s[0].source),
            ("Whole piece", SectionSource::WholePiece)
        );
        assert_eq!((s[0].first_measure_index, s[0].last_measure_index), (0, 3));
    }

    #[test]
    fn a_mark_on_the_first_measure_needs_no_opening_stretch() {
        let ms: Vec<_> = (0..4).map(measure).collect();
        let mut mk = marks(4);
        mk[0].rehearsal = Some("A".into());
        mk[2].title = Some("Trio".into());
        let s = derive(&ms, &mk);
        let got: Vec<_> = s
            .iter()
            .map(|s| {
                (
                    s.label.as_str(),
                    s.first_measure_index,
                    s.last_measure_index,
                )
            })
            .collect();
        assert_eq!(got, [("A", 0, 1), ("Trio", 2, 3)]);
    }

    #[test]
    fn repeat_barlines_are_not_section_boundaries() {
        let mut ms: Vec<_> = (0..4).map(measure).collect();
        ms[1].barline_right = Some(Barline {
            style: Some("light-heavy".into()),
            repeat: Some(crate::score::model::RepeatMark {
                direction: crate::score::model::RepeatDirection::Backward,
                times: None,
            }),
            ending: None,
        });
        assert_eq!(derive(&ms, &marks(4)).len(), 1);
        ms[1].barline_right = Some(Barline {
            style: Some("light-light".into()),
            repeat: None,
            ending: None,
        });
        let s = derive(&ms, &marks(4));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].label, "mm. 1–2");
        assert_eq!(s[1].label, "mm. 3–4");
        assert_eq!(s[1].source, SectionSource::DoubleBarline);
    }

    #[test]
    fn rehearsal_mark_beats_title_beats_barline_and_ids_are_assigned() {
        let mut ms: Vec<_> = (0..3).map(measure).collect();
        ms[0].barline_right = Some(Barline {
            style: Some("light-light".into()),
            repeat: None,
            ending: None,
        });
        let mut mk = marks(3);
        mk[1].rehearsal = Some("B".into());
        mk[1].title = Some("ignored".into());
        let s = derive(&ms, &mk);
        assert_eq!(s[1].label, "B");
        assert_eq!(s[1].source, SectionSource::RehearsalMark);
        assert_eq!(
            s.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["s1", "s2"]
        );
        let mut notes = vec![];
        assign(&mut ms, &mut notes, &s);
        assert_eq!(ms[0].section_id, "s1");
        assert_eq!(ms[2].section_id, "s2");
    }
}
