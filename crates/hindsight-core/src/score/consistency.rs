//! The time-signature consistency check (FR-006).

use super::model::{Barline, ConsistencyIssue, IssueKind, Measure};
use crate::types::Rational;
use num_rational::Ratio;

/// What the checker needs to know about a measure besides the written [`Measure`].
#[derive(Debug, Clone)]
pub(crate) struct MeasureVoices {
    /// The measure has no time signature to check against (`<senza-misura>`).
    pub unmetered: bool,
    /// Latest end time of each voice, counting notes, rests, `<forward>` and `<backup>`.
    pub voice_ends: Vec<(String, Ratio<i64>)>,
}

/// True for a double or final barline style.
fn is_double(style: Option<&str>) -> bool {
    matches!(
        style,
        Some("light-light" | "light-heavy" | "heavy-light" | "heavy-heavy")
    )
}

/// True when the barline marks a repeat, an ending or a double barline.
fn marks_boundary(b: &Option<Barline>) -> bool {
    match b {
        None => false,
        Some(b) => b.repeat.is_some() || b.ending.is_some() || is_double(b.style.as_deref()),
    }
}

/// Check every measure. Overfull is always an issue. Underfull is allowed for an implicit
/// measure, the first measure (pickup), the last measure, and a pair of adjacent underfull
/// measures across a repeat, double barline or ending boundary that add up to one full measure.
pub(crate) fn check(measures: &[Measure], voices: &[MeasureVoices]) -> Vec<ConsistencyIssue> {
    let n = measures.len();
    let mut issues = Vec::new();
    let underfull: Vec<bool> = measures
        .iter()
        .zip(voices)
        .map(|(m, v)| !v.unmetered && m.actual_length.0 < m.expected_length.0)
        .collect();
    let mut paired = vec![false; n];
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (&measures[i], &measures[i + 1]);
        if underfull[i]
            && underfull[i + 1]
            && a.expected_length == b.expected_length
            && a.actual_length.0 + b.actual_length.0 == a.expected_length.0
            && (marks_boundary(&a.barline_right) || marks_boundary(&b.barline_left))
        {
            paired[i] = true;
            paired[i + 1] = true;
        }
    }
    for (i, (m, v)) in measures.iter().zip(voices).enumerate() {
        if v.unmetered {
            continue;
        }
        let expected = m.expected_length.0;
        for (voice, end) in &v.voice_ends {
            if *end > expected {
                issues.push(ConsistencyIssue {
                    measure_index: m.index,
                    measure_number: m.number.clone(),
                    voice: voice.clone(),
                    expected_length: m.expected_length,
                    actual_length: Rational(*end),
                    kind: IssueKind::Overfull,
                });
            }
        }
        if underfull[i] && !(m.implicit || i == 0 || i == n - 1 || paired[i]) {
            let voice = v
                .voice_ends
                .iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(v, _)| v.clone())
                .unwrap_or_else(|| "1".to_string());
            issues.push(ConsistencyIssue {
                measure_index: m.index,
                measure_number: m.number.clone(),
                voice,
                expected_length: m.expected_length,
                actual_length: m.actual_length,
                kind: IssueKind::Underfull,
            });
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::model::{RepeatDirection, RepeatMark, TimeSignature};

    /// A 4/4 measure of `actual` quarter notes.
    fn measure(index: usize, actual: i64, implicit: bool) -> Measure {
        Measure {
            index,
            number: (index + 1).to_string(),
            time_signature: TimeSignature {
                beats: 4,
                beat_type: 4,
            },
            expected_length: Rational::new(4, 1),
            actual_length: Rational::new(actual, 1),
            implicit,
            barline_left: None,
            barline_right: None,
            jumps: vec![],
            section_id: "s1".into(),
        }
    }

    /// One voice per measure, ending where the measure's actual length ends.
    fn voices(ms: &[Measure]) -> Vec<MeasureVoices> {
        ms.iter()
            .map(|m| MeasureVoices {
                unmetered: false,
                voice_ends: vec![("1".into(), m.actual_length.0)],
            })
            .collect()
    }

    /// Check the measures with the voices implied by their lengths.
    fn run(ms: &[Measure]) -> Vec<ConsistencyIssue> {
        check(ms, &voices(ms))
    }

    #[test]
    fn full_measures_are_fine() {
        assert!(run(&[measure(0, 4, false), measure(1, 4, false)]).is_empty());
    }

    #[test]
    fn overfull_is_always_an_issue_even_when_implicit_or_last() {
        let ms = [
            measure(0, 5, true),
            measure(1, 4, false),
            measure(2, 6, false),
        ];
        let issues = run(&ms);
        assert_eq!(issues.len(), 2);
        assert!(issues.iter().all(|i| i.kind == IssueKind::Overfull));
        assert_eq!(issues[0].measure_index, 0);
        assert_eq!(issues[1].actual_length, Rational::new(6, 1));
    }

    #[test]
    fn underfull_exceptions() {
        // pickup (first), implicit, last
        assert!(
            run(&[
                measure(0, 1, false),
                measure(1, 4, false),
                measure(2, 4, false),
                measure(3, 2, false)
            ])
            .is_empty()
        );
        assert!(
            run(&[
                measure(0, 4, false),
                measure(1, 3, true),
                measure(2, 4, false)
            ])
            .is_empty()
        );
        // an ordinary underfull middle measure is an issue
        let issues = run(&[
            measure(0, 4, false),
            measure(1, 3, false),
            measure(2, 4, false),
        ]);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::Underfull);
        assert_eq!(issues[0].measure_index, 1);
        assert_eq!(issues[0].actual_length, Rational::new(3, 1));
    }

    #[test]
    fn split_measures_across_a_repeat_pair_up() {
        let mut ms = vec![
            measure(0, 4, false),
            measure(1, 3, false),
            measure(2, 1, false),
            measure(3, 4, false),
            measure(4, 4, false),
        ];
        // no boundary mark: both are issues
        assert_eq!(run(&ms).len(), 2);
        ms[1].barline_right = Some(Barline {
            style: None,
            repeat: Some(RepeatMark {
                direction: RepeatDirection::Backward,
                times: None,
            }),
            ending: None,
        });
        assert!(run(&ms).is_empty());
        // lengths that do not add up to a full measure are not a pair
        ms[2].actual_length = Rational::new(2, 1);
        assert_eq!(run(&ms).len(), 2);
    }

    #[test]
    fn double_barline_pairs() {
        let mut ms = vec![
            measure(0, 4, false),
            measure(1, 2, false),
            measure(2, 2, false),
            measure(3, 4, false),
            measure(4, 4, false),
        ];
        ms[1].barline_right = Some(Barline {
            style: Some("light-light".into()),
            repeat: None,
            ending: None,
        });
        assert!(run(&ms).is_empty());
    }

    #[test]
    fn senza_misura_is_not_checked() {
        let ms = [
            measure(0, 4, false),
            measure(1, 9, false),
            measure(2, 4, false),
        ];
        let mut v = voices(&ms);
        v[1].unmetered = true;
        assert!(check(&ms, &v).is_empty());
    }

    #[test]
    fn voices_are_reported_separately() {
        let ms = [measure(0, 5, false)];
        let v = [MeasureVoices {
            unmetered: false,
            voice_ends: vec![
                ("1".into(), Ratio::new(5, 1)),
                ("2".into(), Ratio::new(4, 1)),
            ],
        }];
        let issues = check(&ms, &v);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].voice, "1");
    }
}
