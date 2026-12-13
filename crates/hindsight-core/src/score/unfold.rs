//! Unfolding repeats, numbered endings and jumps into the playing order (FR-007).
//!
//! Everything is derived from the score's own structure, never from OMR recognition. When the
//! structure cannot be resolved the written order is used and the caller adds an
//! `unfold_fallback` warning.

use super::model::*;
use crate::types::Rational;
use num_rational::Ratio;
use std::collections::HashMap;

/// A volta bracket: the measures it spans and the ending numbers it carries.
struct Bracket {
    start: usize,
    end: usize,
    numbers: Vec<u32>,
}

/// The volta brackets of the score, in written order.
fn brackets(measures: &[Measure]) -> Vec<Bracket> {
    let mut out = Vec::new();
    let mut open: Option<(usize, Vec<u32>)> = None;
    for (i, m) in measures.iter().enumerate() {
        if let Some(e) = m.barline_left.as_ref().and_then(|b| b.ending.as_ref())
            && e.kind == EndingType::Start
        {
            if let Some((s, nums)) = open.take() {
                out.push(Bracket {
                    start: s,
                    end: i - 1,
                    numbers: nums,
                });
            }
            open = Some((i, e.numbers.clone()));
        }
        if let Some(e) = m.barline_right.as_ref().and_then(|b| b.ending.as_ref()) {
            match e.kind {
                EndingType::Stop | EndingType::Discontinue => {
                    if let Some((s, nums)) = open.take() {
                        out.push(Bracket {
                            start: s,
                            end: i,
                            numbers: nums,
                        });
                    }
                }
                EndingType::Start => {}
            }
        }
    }
    if let Some((s, nums)) = open {
        out.push(Bracket {
            start: s,
            end: measures.len() - 1,
            numbers: nums,
        });
    }
    out
}

/// The measure of the mark called `target`, falling back to a lone mark; without a target, the
/// first mark.
fn find_mark(marks: &[(Option<String>, usize)], target: Option<&str>) -> Option<usize> {
    match target {
        Some(t) => marks
            .iter()
            .find(|(l, _)| l.as_deref() == Some(t))
            .or_else(|| {
                if marks.len() == 1 {
                    marks.first()
                } else {
                    None
                }
            })
            .map(|(_, i)| *i),
        None => marks.first().map(|(_, i)| *i),
    }
}

/// The measure indices in playing order, or the reason the structure could not be resolved.
pub(crate) fn playing_order(measures: &[Measure]) -> Result<Vec<usize>, String> {
    let n = measures.len();
    let brackets = brackets(measures);
    let bracket_at: HashMap<usize, usize> = brackets
        .iter()
        .enumerate()
        .map(|(k, b)| (b.start, k))
        .collect();
    let mut segnos = Vec::new();
    let mut codas = Vec::new();
    for (i, m) in measures.iter().enumerate() {
        for j in &m.jumps {
            match j.kind {
                NavigationKind::Segno => segnos.push((j.target.clone(), i)),
                NavigationKind::Coda => codas.push((j.target.clone(), i)),
                _ => {}
            }
        }
    }
    /// The first jump of kind `k` on measure `m`.
    fn has(m: &Measure, k: NavigationKind) -> Option<&JumpMark> {
        m.jumps.iter().find(|j| j.kind == k)
    }

    let mut order = Vec::new();
    let limit = n * 60 + 1000;
    let mut i = 0usize;
    let mut pass = 1u32;
    let mut repeat_start = 0usize;
    let mut ignoring = false;
    let mut jumped = false;
    let mut by_jump = false;
    while i < n {
        if order.len() > limit {
            return Err("the repeat and jump structure never ends".to_string());
        }
        let m = &measures[i];
        if !by_jump
            && !ignoring
            && m.barline_left
                .as_ref()
                .and_then(|b| b.repeat)
                .is_some_and(|r| r.direction == RepeatDirection::Forward)
        {
            repeat_start = i;
            pass = 1;
        }
        by_jump = false;
        if let Some(&k) = bracket_at.get(&i) {
            let b = &brackets[k];
            let play = if ignoring {
                // Repeats are not taken after a D.C. or D.S.: play the last ending of each group.
                brackets
                    .get(k + 1)
                    .is_none_or(|next| next.start != b.end + 1)
            } else {
                b.numbers.is_empty() || b.numbers.contains(&pass)
            };
            if !play {
                i = b.end + 1;
                continue;
            }
        }
        order.push(i);

        if jumped {
            if has(m, NavigationKind::Fine).is_some() {
                break;
            }
            if let Some(tc) = has(m, NavigationKind::Tocoda) {
                let target = find_mark(&codas, tc.target.as_deref()).ok_or_else(|| {
                    format!("measure {} says To Coda but no coda sign exists", m.number)
                })?;
                i = target;
                by_jump = true;
                continue;
            }
        } else if let Some(j) = m
            .jumps
            .iter()
            .find(|j| matches!(j.kind, NavigationKind::Dacapo | NavigationKind::Dalsegno))
        {
            let target = if j.kind == NavigationKind::Dacapo {
                0
            } else {
                find_mark(&segnos, j.target.as_deref()).ok_or_else(|| {
                    format!(
                        "measure {} says D.S. but no matching segno exists",
                        m.number
                    )
                })?
            };
            jumped = true;
            ignoring = true;
            i = target;
            by_jump = true;
            continue;
        }

        if !ignoring
            && let Some(rep) = m.barline_right.as_ref().and_then(|b| b.repeat)
            && rep.direction == RepeatDirection::Backward
        {
            let times = rep.times.unwrap_or(2).max(1);
            if pass < times {
                pass += 1;
                i = repeat_start;
                by_jump = true;
                continue;
            }
            pass = 1;
            repeat_start = i + 1;
        }
        i += 1;
    }
    Ok(order)
}

/// An event of a written measure before it is placed in the unfolded order.
struct Template {
    offset: Ratio<i64>,
    note_ids: Vec<String>,
    simultaneous: bool,
}

/// The events of one written measure: grace notes and single notes alone, simultaneous notes
/// grouped by offset.
fn measure_templates(notes: &[&ScoreNote]) -> Vec<Template> {
    let mut sorted: Vec<&ScoreNote> = notes.to_vec();
    sorted.sort_by_key(|n| (n.offset.0, n.kind != NoteKind::Grace));
    let mut out: Vec<Template> = Vec::new();
    for n in sorted {
        if n.kind == NoteKind::Simultaneous
            && let Some(t) = out
                .iter_mut()
                .rev()
                .find(|t| t.simultaneous && t.offset == n.offset.0)
        {
            t.note_ids.push(n.id.clone());
            continue;
        }
        out.push(Template {
            offset: n.offset.0,
            note_ids: vec![n.id.clone()],
            simultaneous: n.kind == NoteKind::Simultaneous,
        });
    }
    out
}

/// Unfold the score. Returns the unfolded order and, when the written order had to be used, the
/// reason.
pub(crate) fn unfold(measures: &[Measure], notes: &[ScoreNote]) -> (Unfolded, Option<String>) {
    let (order, fallback_reason) = match playing_order(measures) {
        Ok(o) => (o, None),
        Err(why) => ((0..measures.len()).collect(), Some(why)),
    };
    let mut per_measure: Vec<Vec<&ScoreNote>> = vec![Vec::new(); measures.len()];
    for n in notes {
        per_measure[n.measure_index].push(n);
    }
    let templates: Vec<Vec<Template>> =
        per_measure.iter().map(|ns| measure_templates(ns)).collect();

    let mut measure_order = Vec::with_capacity(order.len());
    let mut events = Vec::new();
    let mut start = Ratio::from_integer(0i64);
    let mut passes: HashMap<&str, usize> = HashMap::new();
    let mut prev: Option<usize> = None;
    let mut current_pass = 1usize;
    for (occurrence, &mi) in order.iter().enumerate() {
        measure_order.push(MeasureOccurrence {
            occurrence,
            measure_index: mi,
        });
        let section = measures[mi].section_id.as_str();
        // A new pass starts when the section changes or the music jumps back (ADR 0009).
        let entering = match prev {
            None => true,
            Some(p) => measures[p].section_id != measures[mi].section_id || mi <= p,
        };
        if entering {
            let c = passes.entry(section).or_insert(0);
            *c += 1;
            current_pass = *c;
        }
        prev = Some(mi);
        for (k, t) in templates[mi].iter().enumerate() {
            events.push(UnfoldedEvent {
                index: events.len(),
                occurrence,
                note_ids: t.note_ids.clone(),
                beat: Rational(start + t.offset),
                section_pass: SectionPass {
                    section_id: section.to_string(),
                    pass: current_pass,
                },
                is_measure_start: k == 0,
            });
        }
        start += measures[mi].actual_length.0;
    }
    (
        Unfolded {
            measure_order,
            events,
            fallback: fallback_reason.is_some(),
        },
        fallback_reason,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Rational;

    /// A plain 4/4 measure.
    fn m(index: usize) -> Measure {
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
            section_id: "s1".into(),
        }
    }

    /// A forward repeat barline.
    fn fwd() -> Option<Barline> {
        Some(Barline {
            style: None,
            repeat: Some(RepeatMark {
                direction: RepeatDirection::Forward,
                times: None,
            }),
            ending: None,
        })
    }

    /// A backward repeat barline, repeated `times` times if given.
    fn back(times: Option<u32>) -> Barline {
        Barline {
            style: None,
            repeat: Some(RepeatMark {
                direction: RepeatDirection::Backward,
                times,
            }),
            ending: None,
        }
    }

    /// A navigation mark of the given kind.
    fn jump(kind: NavigationKind, target: Option<&str>) -> JumpMark {
        JumpMark {
            kind,
            target: target.map(str::to_string),
        }
    }

    #[test]
    fn plain_repeat_and_times() {
        let mut ms: Vec<_> = (0..4).map(m).collect();
        ms[1].barline_left = fwd();
        ms[2].barline_right = Some(back(None));
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 2, 1, 2, 3]);
        ms[2].barline_right = Some(back(Some(3)));
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 2, 1, 2, 1, 2, 3]);
    }

    #[test]
    fn backward_repeat_without_forward_goes_to_the_start_and_sections_chain() {
        let mut ms: Vec<_> = (0..4).map(m).collect();
        ms[1].barline_right = Some(back(None));
        ms[3].barline_right = Some(back(None));
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 0, 1, 2, 3, 2, 3]);
    }

    #[test]
    fn numbered_endings() {
        let mut ms: Vec<_> = (0..5).map(m).collect();
        ms[0].barline_left = fwd();
        ms[1].barline_left = Some(Barline {
            style: None,
            repeat: None,
            ending: Some(EndingMark {
                numbers: vec![1],
                kind: EndingType::Start,
            }),
        });
        ms[1].barline_right = Some(Barline {
            style: None,
            repeat: Some(RepeatMark {
                direction: RepeatDirection::Backward,
                times: None,
            }),
            ending: Some(EndingMark {
                numbers: vec![1],
                kind: EndingType::Stop,
            }),
        });
        ms[2].barline_left = Some(Barline {
            style: None,
            repeat: None,
            ending: Some(EndingMark {
                numbers: vec![2],
                kind: EndingType::Start,
            }),
        });
        ms[2].barline_right = Some(Barline {
            style: None,
            repeat: None,
            ending: Some(EndingMark {
                numbers: vec![2],
                kind: EndingType::Discontinue,
            }),
        });
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 0, 2, 3, 4]);
    }

    #[test]
    fn three_endings_with_three_passes() {
        let mut ms: Vec<_> = (0..6).map(m).collect();
        ms[0].barline_left = fwd();
        let start = |n: u32| {
            Some(Barline {
                style: None,
                repeat: None,
                ending: Some(EndingMark {
                    numbers: vec![n],
                    kind: EndingType::Start,
                }),
            })
        };
        let stop = |n: u32, rep: bool| {
            Some(Barline {
                style: None,
                repeat: rep.then_some(RepeatMark {
                    direction: RepeatDirection::Backward,
                    times: Some(3),
                }),
                ending: Some(EndingMark {
                    numbers: vec![n],
                    kind: EndingType::Stop,
                }),
            })
        };
        ms[1].barline_left = start(1);
        ms[1].barline_right = stop(1, true);
        ms[2].barline_left = start(2);
        ms[2].barline_right = stop(2, true);
        ms[3].barline_left = start(3);
        ms[3].barline_right = stop(3, false);
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 0, 2, 0, 3, 4, 5]);
    }

    #[test]
    fn da_capo_al_fine_ignores_repeats() {
        let mut ms: Vec<_> = (0..4).map(m).collect();
        ms[0].barline_left = fwd();
        ms[1].barline_right = Some(back(None));
        ms[1].jumps = vec![jump(NavigationKind::Fine, None)];
        ms[3].jumps = vec![jump(NavigationKind::Dacapo, None)];
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 0, 1, 2, 3, 0, 1]);
    }

    #[test]
    fn dal_segno_al_coda() {
        let mut ms: Vec<_> = (0..6).map(m).collect();
        ms[1].jumps = vec![jump(NavigationKind::Segno, Some("s"))];
        ms[2].jumps = vec![jump(NavigationKind::Tocoda, Some("c"))];
        ms[3].jumps = vec![jump(NavigationKind::Dalsegno, Some("s"))];
        ms[4].jumps = vec![jump(NavigationKind::Coda, Some("c"))];
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 2, 3, 1, 2, 4, 5]);
    }

    #[test]
    fn unresolvable_structure_is_reported() {
        let mut ms: Vec<_> = (0..3).map(m).collect();
        ms[2].jumps = vec![jump(NavigationKind::Dalsegno, Some("x"))];
        assert!(playing_order(&ms).unwrap_err().contains("segno"));
        let (u, why) = unfold(&ms, &[]);
        assert!(u.fallback && why.is_some());
        assert_eq!(u.measure_order.len(), 3);
    }

    #[test]
    fn a_repeat_that_never_ends_is_caught() {
        // Two D.C. marks cannot loop forever because a jump is taken only once.
        let mut ms: Vec<_> = (0..2).map(m).collect();
        ms[1].jumps = vec![jump(NavigationKind::Dacapo, None)];
        assert_eq!(playing_order(&ms).unwrap(), [0, 1, 0, 1]);
    }
}
