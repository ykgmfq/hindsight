//! The aggregate report over the takes of one score (FR-015, SC-011).
//!
//! [`build`] is a pure function of every take's analyses and the score's review status. Each
//! take counts once: either it is included with its latest successful `analysed` analysis, or it
//! is counted under exactly one reason in `Report.excluded`.

use super::findings::{self, Scope};
use super::groups::{self, Sample, stat};
use super::take::{report_notes, section_labels};
use super::{methods, reference, unreviewed_notice};
use crate::analysis::confidence::THRESHOLD;
use crate::error::{Error, Result};
use crate::score::model::ScoreStructure;
use crate::types::{
    AggregateExcluded, AggregateReport, Analysis, AnalysisState, IncludedTake, Outcome,
    ReportCommon, ReportId, ReportKind, ReviewStatus, ScoreId, SectionTempoStat, TakeId, Timestamp,
};
use std::collections::BTreeSet;

/// One take of the score and everything the aggregate needs to decide about it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TakeInput<'a> {
    /// The take.
    pub take_id: &'a TakeId,
    /// All analyses of the take, in the order they were queued (any state).
    pub analyses: &'a [Analysis],
    /// True when ear training is on and the take has no rating (FR-018): the take is left out and
    /// counted under `excluded.unrated`.
    pub unrated: bool,
}

/// The take's latest successful analysis: state `succeeded` with an outcome, the latest
/// `finished_at` (then `queued_at`) wins, and a later entry wins a tie.
pub(crate) fn latest_successful(analyses: &[Analysis]) -> Option<&Analysis> {
    analyses
        .iter()
        .filter(|a| a.state == AnalysisState::Succeeded && a.outcome.is_some())
        .fold(None, |best: Option<&Analysis>, a| match best {
            Some(b) if (b.finished_at, b.queued_at) > (a.finished_at, a.queued_at) => Some(b),
            _ => Some(a),
        })
}

/// Build the aggregate of `takes`, which must be all the takes of `score_id` (their number is
/// `takes_total`); `score` is that score's structure and `review_status` its status now.
///
/// Order of the exclusion reasons, each take counted once: `unrated`, then `not_analysed` (no
/// successful analysis), then by the latest successful analysis's outcome `low_confidence` or
/// `not_analysable`. An analysis that belongs to another score is an internal error.
///
/// Findings need samples from at least 2 takes; with fewer included takes `low_sample` is true.
/// `section_tempo` gives, per section of the score that was played, the mean tempo ratio and
/// the drift over every pass in every included take.
pub(crate) fn build(
    score_id: &ScoreId,
    score: &ScoreStructure,
    review_status: ReviewStatus,
    takes: &[TakeInput<'_>],
) -> Result<AggregateReport> {
    let mut included = Vec::new();
    let mut used: Vec<&Analysis> = Vec::new();
    let mut excluded = AggregateExcluded::default();

    for t in takes {
        if t.unrated {
            excluded.unrated += 1;
            continue;
        }
        let Some(a) = latest_successful(t.analyses) else {
            excluded.not_analysed += 1;
            continue;
        };
        if &a.score_id != score_id {
            return Err(Error::internal(format!(
                "analysis {} belongs to another score than {score_id}",
                a.id
            )));
        }
        match a.outcome {
            Some(Outcome::Analysed) if a.result.is_some() => {
                included.push(IncludedTake {
                    take_id: t.take_id.clone(),
                    analysis_id: a.id.clone(),
                    analysis_version: a.versions.analysis_version.clone(),
                });
                used.push(a);
            }
            Some(Outcome::NotAnalysable) => excluded.not_analysable += 1,
            // Low confidence, and an `analysed` outcome with no result (which cannot be used).
            _ => excluded.low_confidence += 1,
        }
    }

    let mut all_notes = Vec::new();
    for (i, a) in used.iter().enumerate() {
        if let Some(r) = &a.result {
            all_notes.push((i, report_notes(r, score)?));
        }
    }
    let samples: Vec<Sample<'_>> = all_notes
        .iter()
        .flat_map(|(take, notes)| notes.iter().map(move |note| Sample { take: *take, note }))
        .collect();
    let grouped = groups::compute(&samples);
    let found = findings::derive(
        &grouped,
        Scope::Aggregate { takes: used.len() },
        &section_labels(score),
    );

    let versions: BTreeSet<String> = used
        .iter()
        .map(|a| a.versions.analysis_version.clone())
        .collect();

    let common = ReportCommon {
        id: ReportId::generate(),
        kind: ReportKind::Aggregate,
        score_id: score_id.clone(),
        created_at: Timestamp::now(),
        reference: reference::reference(),
        score_review_status: review_status,
        unreviewed_notice: unreviewed_notice(review_status),
        groups: grouped.groups,
        grouping_exclusions: grouped.exclusions,
        findings: found.findings,
        low_sample: found.low_sample,
        methods: methods(
            versions.into_iter().collect(),
            THRESHOLD,
            findings::THRESHOLDS,
        ),
    };

    Ok(AggregateReport {
        common,
        included,
        excluded,
        takes_total: takes.len(),
        section_tempo: section_tempo(score, &used),
    })
}

/// Tempo per section across the included takes, in the score's section order.
fn section_tempo(score: &ScoreStructure, used: &[&Analysis]) -> Vec<SectionTempoStat> {
    score
        .sections
        .iter()
        .filter_map(|section| {
            let passes: Vec<_> = used
                .iter()
                .filter_map(|a| a.result.as_ref())
                .flat_map(|r| r.tempo.section_passes.iter())
                .filter(|p| p.section_id == section.id)
                .collect();
            if passes.is_empty() {
                return None;
            }
            let finite = |f: fn(&crate::types::SectionPassTempo) -> f64| -> Vec<f64> {
                passes
                    .iter()
                    .map(|p| f(p))
                    .filter(|v| v.is_finite())
                    .collect()
            };
            Some(SectionTempoStat {
                section_id: section.id.clone(),
                label: section.label.clone(),
                mean_ratio_to_overall: stat(&finite(|p| p.ratio_to_overall)),
                drift_percent: stat(&finite(|p| p.drift_percent)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::take::fixtures::*;
    use super::*;
    use crate::score::model::{Fingering, Pitch, Step};
    use crate::types::{AnalysisResult, Reason, Timestamp};

    /// 12 C#4 notes on the A string; a take plays them `dev` cents off.
    fn sc() -> ScoreStructure {
        let notes: Vec<_> = (0..12)
            .map(|_| {
                (
                    Pitch::new(Step::C, 1, 4),
                    Some(1u8),
                    Some(Fingering::Finger(1)),
                    "s1",
                )
            })
            .collect();
        score(&notes)
    }

    /// An analysed result whose notes deviate `dev` cents on average, with the given tempo drift.
    fn played(dev: f64, drift: f64) -> AnalysisResult {
        let m = (0..12)
            .map(|i| matched(i, Some(dev + [-1.0, 1.0][i % 2]), Some(2.0), i % 2 == 0))
            .collect();
        let mut r = result(m, 0.9);
        r.tempo.section_passes[0].drift_percent = drift;
        r.tempo.section_passes[0].ratio_to_overall = 1.0 + drift / 100.0;
        r
    }

    /// A take of `score_id` with one analysis of the given outcome and result.
    fn take_with(
        score_id: &ScoreId,
        outcome: Outcome,
        res: Option<AnalysisResult>,
    ) -> (TakeId, Vec<Analysis>) {
        let take = TakeId::generate();
        let reason = (outcome != Outcome::Analysed).then(|| Reason::new("x", "y"));
        let a = analysis(&take, score_id, outcome, res, reason);
        (take, vec![a])
    }

    /// The aggregate inputs of the given takes: id, analyses and whether the take is unrated.
    fn inputs<'a>(v: &'a [(TakeId, Vec<Analysis>, bool)]) -> Vec<TakeInput<'a>> {
        v.iter()
            .map(|(t, a, u)| TakeInput {
                take_id: t,
                analyses: a,
                unrated: *u,
            })
            .collect()
    }

    #[test]
    fn four_takes_give_groups_and_a_finding() {
        let score_id = ScoreId::generate();
        let sc = sc();
        let takes: Vec<_> = [(-18.0, 2.0), (-19.0, 4.0), (-17.0, 6.0), (-18.0, 8.0)]
            .iter()
            .map(|(d, dr)| {
                let (t, a) = take_with(&score_id, Outcome::Analysed, Some(played(*d, *dr)));
                (t, a, false)
            })
            .collect();
        let r = build(&score_id, &sc, ReviewStatus::Checked, &inputs(&takes)).unwrap();
        assert_eq!(r.common.kind, ReportKind::Aggregate);
        assert_eq!(r.takes_total, 4);
        assert_eq!(r.included.len(), 4);
        assert_eq!(r.excluded, AggregateExcluded::default());
        assert_eq!(r.included[0].take_id, takes[0].0);
        assert_eq!(r.included[0].analysis_id, takes[0].1[0].id);
        assert_eq!(r.included[0].analysis_version, "1.0.0");
        assert_eq!(r.common.methods.analysis_versions, ["1.0.0"]);
        let c = &r.common.groups.by_pitch[0];
        assert_eq!(
            (c.key.as_str(), c.intonation_cents.n, c.takes),
            ("C#4", 48, 4)
        );
        assert!((c.intonation_cents.mean.unwrap() + 18.0).abs() < 1e-9);
        assert_eq!(r.common.groups.by_string[0].key, "A");
        assert_eq!(r.common.groups.by_position[0].key, "II-ext");
        assert_eq!(r.common.groups.by_section[0].key, "s1");
        assert_eq!(r.common.groups.by_subdivision[0].key, "beat");
        assert!(!r.common.low_sample);
        let f = &r.common.findings[0];
        assert_eq!(
            f.text,
            "C#4 averages -18 cents, n=48, mostly on the A string."
        );
        assert_eq!((f.n, f.takes), (48, 4));
        assert!(r.common.unreviewed_notice.is_none());
        // Drift per section across the four takes: 2, 4, 6, 8 -> mean 5.
        assert_eq!(r.section_tempo.len(), 1);
        assert_eq!(r.section_tempo[0].section_id, "s1");
        assert_eq!(r.section_tempo[0].label, "Section s1");
        assert_eq!(r.section_tempo[0].drift_percent.n, 4);
        assert!((r.section_tempo[0].drift_percent.mean.unwrap() - 5.0).abs() < 1e-9);
        assert_schema_valid("AggregateReport", &r);
    }

    #[test]
    fn one_take_is_a_low_sample_with_no_findings_but_n_shown() {
        let score_id = ScoreId::generate();
        let (t, a) = take_with(&score_id, Outcome::Analysed, Some(played(-18.0, 3.0)));
        let takes = [(t, a, false)];
        let r = build(&score_id, &sc(), ReviewStatus::Unreviewed, &inputs(&takes)).unwrap();
        assert!(r.common.low_sample);
        assert!(r.common.findings.is_empty());
        assert_eq!(r.common.groups.by_pitch[0].intonation_cents.n, 12);
        assert!(r.common.unreviewed_notice.is_some());
        assert_schema_valid("AggregateReport", &r);
    }

    #[test]
    fn exclusions_are_counted_by_reason_and_each_take_once() {
        let score_id = ScoreId::generate();
        let sc = sc();
        let (t1, a1) = take_with(&score_id, Outcome::Analysed, Some(played(-18.0, 1.0)));
        let (t2, a2) = take_with(&score_id, Outcome::LowConfidence, Some(result(vec![], 0.2)));
        let (t3, a3) = take_with(&score_id, Outcome::NotAnalysable, None);
        let (t4, a4) = take_with(&score_id, Outcome::Analysed, Some(played(-18.0, 1.0)));
        let t5 = TakeId::generate(); // never analysed
        let t6 = TakeId::generate(); // only a failed analysis
        let mut failed = analysis(&t6, &score_id, Outcome::Analysed, None, None);
        failed.state = AnalysisState::Failed;
        failed.outcome = None;
        let t7 = TakeId::generate(); // still running
        let mut running = analysis(&t7, &score_id, Outcome::Analysed, None, None);
        running.state = AnalysisState::Running;
        running.outcome = None;
        let takes = [
            TakeInput {
                take_id: &t1,
                analyses: &a1,
                unrated: false,
            },
            TakeInput {
                take_id: &t2,
                analyses: &a2,
                unrated: false,
            },
            TakeInput {
                take_id: &t3,
                analyses: &a3,
                unrated: false,
            },
            // Unrated wins over everything else.
            TakeInput {
                take_id: &t4,
                analyses: &a4,
                unrated: true,
            },
            TakeInput {
                take_id: &t5,
                analyses: &[],
                unrated: false,
            },
            TakeInput {
                take_id: &t6,
                analyses: std::slice::from_ref(&failed),
                unrated: false,
            },
            TakeInput {
                take_id: &t7,
                analyses: std::slice::from_ref(&running),
                unrated: false,
            },
        ];
        let r = build(&score_id, &sc, ReviewStatus::Checked, &takes).unwrap();
        assert_eq!(r.takes_total, 7);
        assert_eq!(r.included.len(), 1);
        assert_eq!(
            r.excluded,
            AggregateExcluded {
                low_confidence: 1,
                not_analysable: 1,
                not_analysed: 3,
                unrated: 1
            }
        );
        assert_eq!(
            r.included.len()
                + r.excluded.low_confidence
                + r.excluded.not_analysable
                + r.excluded.not_analysed
                + r.excluded.unrated,
            r.takes_total
        );
        // The excluded takes add no samples.
        assert_eq!(r.common.groups.by_pitch[0].intonation_cents.n, 12);
        assert_schema_valid("AggregateReport", &r);
    }

    #[test]
    fn no_included_take_still_gives_a_valid_report() {
        let score_id = ScoreId::generate();
        let r = build(&score_id, &sc(), ReviewStatus::Checked, &[]).unwrap();
        assert_eq!(r.takes_total, 0);
        assert!(r.included.is_empty() && r.section_tempo.is_empty());
        assert!(r.common.low_sample && r.common.findings.is_empty());
        assert!(r.common.methods.analysis_versions.is_empty());
        assert_schema_valid("AggregateReport", &r);
    }

    #[test]
    fn only_the_latest_successful_analysis_of_a_take_counts() {
        let score_id = ScoreId::generate();
        let take = TakeId::generate();
        let older = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(played(-30.0, 1.0)),
            None,
        );
        let mut newer = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(played(-10.0, 1.0)),
            None,
        );
        let mut newest_failed = analysis(&take, &score_id, Outcome::Analysed, None, None);
        newest_failed.state = AnalysisState::Failed;
        newest_failed.outcome = None;
        // Make the ordering explicit instead of relying on the clock.
        let t = |s: &str| s.parse::<Timestamp>().unwrap();
        let mut older = older;
        older.finished_at = Some(t("2026-01-01T00:00:00Z"));
        newer.finished_at = Some(t("2026-01-02T00:00:00Z"));
        newest_failed.finished_at = Some(t("2026-01-03T00:00:00Z"));
        let analyses = [newer.clone(), older, newest_failed];
        assert_eq!(latest_successful(&analyses).map(|a| &a.id), Some(&newer.id));
        let takes = [TakeInput {
            take_id: &take,
            analyses: &analyses,
            unrated: false,
        }];
        let r = build(&score_id, &sc(), ReviewStatus::Checked, &takes).unwrap();
        assert_eq!(r.included[0].analysis_id, newer.id);
        assert!((r.common.groups.by_pitch[0].intonation_cents.mean.unwrap() + 10.0).abs() < 1e-9);
        // A later low-confidence analysis replaces an earlier good one.
        let mut lc = analysis(
            &take,
            &score_id,
            Outcome::LowConfidence,
            Some(result(vec![], 0.1)),
            Some(Reason::new("x", "y")),
        );
        lc.finished_at = Some(t("2026-01-04T00:00:00Z"));
        let analyses = [newer, lc];
        let takes = [TakeInput {
            take_id: &take,
            analyses: &analyses,
            unrated: false,
        }];
        let r = build(&score_id, &sc(), ReviewStatus::Checked, &takes).unwrap();
        assert!(r.included.is_empty());
        assert_eq!(r.excluded.low_confidence, 1);
    }

    #[test]
    fn analysis_versions_are_listed_once_each_sorted() {
        let score_id = ScoreId::generate();
        let mut takes = Vec::new();
        for v in ["1.1.0", "1.0.0", "1.1.0"] {
            let (t, mut a) = take_with(&score_id, Outcome::Analysed, Some(played(-18.0, 1.0)));
            a[0].versions.analysis_version = v.to_string();
            takes.push((t, a, false));
        }
        let r = build(&score_id, &sc(), ReviewStatus::Checked, &inputs(&takes)).unwrap();
        assert_eq!(r.common.methods.analysis_versions, ["1.0.0", "1.1.0"]);
        let listed: Vec<_> = r
            .included
            .iter()
            .map(|i| i.analysis_version.as_str())
            .collect();
        assert_eq!(listed, ["1.1.0", "1.0.0", "1.1.0"]);
    }

    #[test]
    fn an_analysis_of_another_score_is_refused() {
        let score_id = ScoreId::generate();
        let (t, a) = take_with(
            &ScoreId::generate(),
            Outcome::Analysed,
            Some(played(-18.0, 1.0)),
        );
        let takes = [(t, a, false)];
        assert!(build(&score_id, &sc(), ReviewStatus::Checked, &inputs(&takes)).is_err());
    }

    #[test]
    fn grouping_exclusions_add_up_across_takes() {
        let score_id = ScoreId::generate();
        // A score whose notes carry no string or fingering.
        let notes: Vec<_> = (0..12)
            .map(|_| (Pitch::new(Step::D, 0, 4), None, None, "s1"))
            .collect();
        let sc = score(&notes);
        let takes: Vec<_> = (0..2)
            .map(|_| {
                let (t, a) = take_with(&score_id, Outcome::Analysed, Some(played(3.0, 1.0)));
                (t, a, false)
            })
            .collect();
        let r = build(&score_id, &sc, ReviewStatus::Checked, &inputs(&takes)).unwrap();
        assert_eq!(r.common.grouping_exclusions.no_string_marking, 24);
        assert_eq!(r.common.grouping_exclusions.no_position, 24);
        assert!(r.common.groups.by_string.is_empty() && r.common.groups.by_position.is_empty());
        assert_eq!(r.common.groups.by_pitch[0].intonation_cents.n, 24);
        assert_schema_valid("AggregateReport", &r);
    }
}
