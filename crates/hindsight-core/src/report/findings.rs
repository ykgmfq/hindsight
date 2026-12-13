//! Findings: notable patterns phrased from fixed templates (research R14, FR-016).
//!
//! A group gets a finding for a figure when
//!
//! - intonation: n >= 8, |mean| >= 8 cents and |mean| > 2 x SE;
//! - rhythm: n >= 8, |mean| >= 15 ms and |mean| > 2 x SE;
//! - in an aggregate, the samples also come from at least 2 takes.
//!
//! Qualifiers: "mostly on the A string" when at least 60 % of the samples were played on one
//! string, and "after a shift" when at least 60 % came after a shift. Findings are ordered by
//! |mean| / SE (largest first), then by dimension, key and kind, so the list is deterministic.
//!
//! `low_sample` is true when no group in the report reaches the minimum n (or, for an aggregate,
//! when fewer than 2 takes contributed), that is, when the report cannot support a strong claim.

use super::groups::{Dimension, Facts, GroupDetail, Grouped, string_name};
use crate::types::{Finding, FindingGroup, FindingKind, FindingThresholds, Unit};
use std::collections::HashMap;

/// The fixed thresholds, also written to `Report.methods.finding_thresholds`.
pub(crate) const THRESHOLDS: FindingThresholds = FindingThresholds {
    min_n: 8,
    min_takes_aggregate: 2,
    intonation_cents: 8.0,
    rhythm_ms: 15.0,
};

/// Share of the samples that makes a qualifier apply.
const QUALIFIER_SHARE: f64 = 0.60;

/// The result of looking for findings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    pub findings: Vec<Finding>,
    pub low_sample: bool,
}

/// Where the report's figures come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// One take.
    Take,
    /// An aggregate over this many included takes.
    Aggregate { takes: usize },
}

/// Find the findings of `grouped`. `section_labels` maps section ids to labels for the wording.
pub(crate) fn derive(
    grouped: &Grouped,
    scope: Scope,
    section_labels: &HashMap<String, String>,
) -> Found {
    let t = THRESHOLDS;
    let mut candidates: Vec<(f64, usize, &GroupDetail, FindingKind, Finding)> = Vec::new();
    let mut enough = false;
    for (order, d) in grouped.details.iter().enumerate() {
        enough |= d.intonation.n >= t.min_n || d.rhythm.n >= t.min_n;
        for (kind, facts, min_mean) in [
            (FindingKind::Intonation, &d.intonation, t.intonation_cents),
            (FindingKind::Rhythm, &d.rhythm, t.rhythm_ms),
        ] {
            if let Some((ratio, finding)) = judge(d, kind, facts, min_mean, scope, section_labels) {
                candidates.push((ratio, order, d, kind, finding));
            }
        }
    }
    // The detail order is dimension then group order, so `order` breaks ties by dimension and
    // key; intonation comes before rhythm on a full tie.
    candidates.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.cmp(&b.1))
            .then((a.3 == FindingKind::Rhythm).cmp(&(b.3 == FindingKind::Rhythm)))
    });
    let low_sample =
        !enough || matches!(scope, Scope::Aggregate { takes } if takes < t.min_takes_aggregate);
    Found {
        findings: candidates.into_iter().map(|c| c.4).collect(),
        low_sample,
    }
}

fn judge(
    d: &GroupDetail,
    kind: FindingKind,
    f: &Facts,
    min_mean: f64,
    scope: Scope,
    labels: &HashMap<String, String>,
) -> Option<(f64, Finding)> {
    let t = THRESHOLDS;
    let (mean, se) = (f.mean?, f.se?);
    if f.n < t.min_n || mean.abs() < min_mean || mean.abs() <= 2.0 * se {
        return None;
    }
    if matches!(scope, Scope::Aggregate { .. }) && f.takes < t.min_takes_aggregate {
        return None;
    }
    let ratio = if se > 0.0 {
        mean.abs() / se
    } else {
        f64::INFINITY
    };
    let unit = match kind {
        FindingKind::Intonation => Unit::Cents,
        FindingKind::Rhythm => Unit::Ms,
    };

    let share = |count: usize| count as f64 / f.n as f64 >= QUALIFIER_SHARE;
    let mut qualifiers = Vec::new();
    if d.dimension != Dimension::String
        && let Some((string, count)) = f.top_string
        && share(count)
    {
        qualifiers.push(format!("mostly on the {} string", string_name(string)));
    }
    let shifted = share(f.after_shift);
    if shifted {
        qualifiers.push("after a shift".to_string());
    }

    let text = text(d, kind, mean, f.n, &qualifiers, labels);
    Some((
        ratio,
        Finding {
            kind,
            text,
            group: FindingGroup {
                dimension: d.dimension.name().to_string(),
                key: d.key.clone(),
            },
            mean,
            unit,
            n: f.n,
            takes: f.takes,
            qualifiers,
        },
    ))
}

/// The subject of a sentence for a group.
fn subject(d: &GroupDetail, labels: &HashMap<String, String>) -> String {
    match d.dimension {
        Dimension::Pitch => d.key.clone(),
        Dimension::String => format!("The {} string", d.key),
        Dimension::Position => format!("The {} position", d.key),
        Dimension::Section => {
            let label = labels.get(&d.key).map(String::as_str).unwrap_or(&d.key);
            format!("Section \"{label}\"")
        }
        Dimension::Subdivision => format!("The {} subdivision", d.key),
    }
}

/// The template: `<subject> averages <signed mean> <unit>[ late|early], n=<n>[, <qualifiers>].`
///
/// For example "C#4 averages -18 cents, n=34, mostly on the A string after a shift." The mean is
/// rounded to a whole number and carries an explicit sign. Rhythm findings add "late" or "early"
/// after the unit.
fn text(
    d: &GroupDetail,
    kind: FindingKind,
    mean: f64,
    n: usize,
    qualifiers: &[String],
    labels: &HashMap<String, String>,
) -> String {
    let figure = match kind {
        FindingKind::Intonation => format!("{mean:+.0} cents"),
        FindingKind::Rhythm => format!(
            "{mean:+.0} ms {}",
            if mean > 0.0 { "late" } else { "early" }
        ),
    };
    let tail = match qualifiers {
        [] => String::new(),
        [q] if q == "after a shift" => ", mostly after a shift".to_string(),
        qs => format!(", {}", qs.join(" ")),
    };
    format!("{} averages {figure}, n={n}{tail}.", subject(d, labels))
}

#[cfg(test)]
mod tests {
    use super::super::groups::{Sample, compute, tests::note};
    use super::*;
    use crate::types::ReportNote;

    fn find(notes: &[ReportNote], scope: Scope) -> Found {
        let samples: Vec<Sample<'_>> = notes
            .iter()
            .enumerate()
            .map(|(i, note)| Sample {
                take: match scope {
                    Scope::Take => 0,
                    Scope::Aggregate { takes } => i % takes.max(1),
                },
                note,
            })
            .collect();
        derive(&compute(&samples), scope, &HashMap::new())
    }

    /// 34 C#4 notes, -18 cents on average with a little spread, on the A string after a shift.
    fn csharp(n: usize, mean: f64) -> Vec<ReportNote> {
        (0..n)
            .map(|i| {
                let mut x = note("C#4", Some(mean + [-2.0, 2.0][i % 2]), None);
                x.string = Some(1);
                x.position = Some("III".into());
                x.after_shift = true;
                x
            })
            .collect()
    }

    #[test]
    fn the_fr016_wording() {
        let f = find(&csharp(34, -18.0), Scope::Take);
        let first = &f.findings[0];
        assert_eq!(
            first.text,
            "C#4 averages -18 cents, n=34, mostly on the A string after a shift."
        );
        assert_eq!(first.kind, FindingKind::Intonation);
        assert_eq!(
            (first.group.dimension.as_str(), first.group.key.as_str()),
            ("pitch", "C#4")
        );
        assert_eq!(
            first.qualifiers,
            ["mostly on the A string", "after a shift"]
        );
        assert_eq!((first.n, first.takes, first.unit), (34, 1, Unit::Cents));
        assert!(!f.low_sample);
    }

    #[test]
    fn qualifier_variants() {
        // Shift only: the notes sit on no common string.
        let mut notes = csharp(10, 12.0);
        for (i, n) in notes.iter_mut().enumerate() {
            n.string = Some(1 + (i % 4) as u8);
        }
        let f = find(&notes, Scope::Take);
        assert_eq!(
            f.findings[0].text,
            "C#4 averages +12 cents, n=10, mostly after a shift."
        );
        // String only.
        let mut notes = csharp(10, 12.0);
        for n in &mut notes {
            n.after_shift = false;
        }
        let f = find(&notes, Scope::Take);
        assert_eq!(
            f.findings[0].text,
            "C#4 averages +12 cents, n=10, mostly on the A string."
        );
        // Neither: 5 of 10 on the string (50 % < 60 %), no shift.
        let mut notes = csharp(10, 12.0);
        for (i, n) in notes.iter_mut().enumerate() {
            n.after_shift = false;
            n.string = if i < 5 { Some(1) } else { Some(2) };
        }
        let f = find(&notes, Scope::Take);
        assert_eq!(f.findings[0].text, "C#4 averages +12 cents, n=10.");
        assert!(f.findings[0].qualifiers.is_empty());
    }

    #[test]
    fn exactly_60_percent_qualifies() {
        let mut notes = csharp(10, -12.0);
        for (i, n) in notes.iter_mut().enumerate() {
            n.after_shift = i < 6;
            n.string = None;
        }
        let f = find(&notes, Scope::Take);
        assert_eq!(f.findings[0].qualifiers, ["after a shift"]);
    }

    #[test]
    fn thresholds_on_n_mean_and_se() {
        // n = 7 is too few.
        assert!(find(&csharp(7, -18.0), Scope::Take).findings.is_empty());
        assert!(find(&csharp(7, -18.0), Scope::Take).low_sample);
        // n = 8 is enough.
        assert!(!find(&csharp(8, -18.0), Scope::Take).findings.is_empty());
        // |mean| below 8 cents is no finding but the sample is not low.
        let small = find(&csharp(20, -7.0), Scope::Take);
        assert!(small.findings.is_empty());
        assert!(!small.low_sample);
        // |mean| of exactly 8 cents qualifies.
        assert!(!find(&csharp(20, -8.0), Scope::Take).findings.is_empty());
        // |mean| not above 2 SE: a big spread around a small mean.
        let noisy: Vec<ReportNote> = (0..8)
            .map(|i| note("C4", Some(if i % 2 == 0 { 40.0 } else { -22.0 }), None))
            .collect();
        let f = find(&noisy, Scope::Take);
        assert!(f.findings.is_empty(), "{:?}", f.findings);
        assert!(!f.low_sample);
    }

    #[test]
    fn rhythm_findings_use_their_own_threshold_and_wording() {
        let late: Vec<ReportNote> = (0..9)
            .map(|i| note("D4", Some(0.0), Some(20.0 + [-1.0, 1.0][i % 2])))
            .collect();
        let f = find(&late, Scope::Take);
        let r = f
            .findings
            .iter()
            .find(|x| x.kind == FindingKind::Rhythm)
            .unwrap();
        assert_eq!(r.text, "D4 averages +20 ms late, n=9.");
        assert_eq!(r.unit, Unit::Ms);
        let early: Vec<ReportNote> = (0..9)
            .map(|i| note("D4", Some(0.0), Some(-16.0 + [-1.0, 1.0][i % 2])))
            .collect();
        let f = find(&early, Scope::Take);
        assert_eq!(
            f.findings
                .iter()
                .find(|x| x.kind == FindingKind::Rhythm)
                .unwrap()
                .text,
            "D4 averages -16 ms early, n=9."
        );
        // 14 ms is under the 15 ms threshold.
        let under: Vec<ReportNote> = (0..9)
            .map(|i| note("D4", Some(0.0), Some(14.0 + [-1.0, 1.0][i % 2])))
            .collect();
        assert!(find(&under, Scope::Take).findings.is_empty());
    }

    #[test]
    fn aggregates_need_two_takes() {
        let notes = csharp(20, -18.0);
        let one = find(&notes, Scope::Aggregate { takes: 1 });
        assert!(one.findings.is_empty());
        assert!(one.low_sample);
        let two = find(&notes, Scope::Aggregate { takes: 2 });
        assert!(!two.findings.is_empty());
        assert!(!two.low_sample);
        assert_eq!(two.findings[0].takes, 2);
        // The same samples all from one take, in a report claiming two: no finding.
        let samples: Vec<Sample<'_>> = notes.iter().map(|note| Sample { take: 0, note }).collect();
        let f = derive(
            &compute(&samples),
            Scope::Aggregate { takes: 2 },
            &HashMap::new(),
        );
        assert!(f.findings.is_empty());
    }

    #[test]
    fn order_is_by_strength_then_key() {
        let mut notes = csharp(10, -18.0); // very consistent
        notes.extend((0..10).map(|i| note("D4", Some(-18.0 + [-8.0, 8.0][i % 2]), None)));
        let f = find(&notes, Scope::Take);
        let pitch: Vec<_> = f
            .findings
            .iter()
            .filter(|x| x.group.dimension == "pitch")
            .map(|x| x.group.key.as_str())
            .collect();
        assert_eq!(
            pitch,
            ["C#4", "D4"],
            "the tighter group is stronger evidence"
        );
        let again = find(&notes, Scope::Take);
        assert_eq!(f, again);
    }

    #[test]
    fn subjects_by_dimension() {
        let mut notes: Vec<ReportNote> = csharp(10, -18.0);
        for n in &mut notes {
            n.subdivision = "1/2".into();
        }
        let labels: HashMap<String, String> = [("s1".to_string(), "mm. 1-8".to_string())].into();
        let samples: Vec<Sample<'_>> = notes.iter().map(|note| Sample { take: 0, note }).collect();
        let f = derive(&compute(&samples), Scope::Take, &labels);
        let text = |dim: &str| {
            f.findings
                .iter()
                .find(|x| x.group.dimension == dim)
                .map(|x| x.text.clone())
                .unwrap()
        };
        assert_eq!(
            text("string"),
            "The A string averages -18 cents, n=10, mostly after a shift."
        );
        assert_eq!(
            text("position"),
            "The III position averages -18 cents, n=10, mostly on the A string after a shift."
        );
        assert_eq!(
            text("section"),
            "Section \"mm. 1-8\" averages -18 cents, n=10, mostly on the A string after a shift."
        );
        assert_eq!(
            text("subdivision"),
            "The 1/2 subdivision averages -18 cents, n=10, mostly on the A string after a shift."
        );
    }

    #[test]
    fn nothing_measured_is_a_low_sample() {
        let f = find(&[], Scope::Take);
        assert!(f.findings.is_empty());
        assert!(f.low_sample);
    }
}
