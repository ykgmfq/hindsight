//! The Overview of a score over takes the engine analysed: groups, findings, the low-sample
//! banner, left-out takes and notes, the unreviewed notice and the reference line.
//!
//! The media fixtures hold no performance of `etude_marked.musicxml`, so the tests synthesise
//! one from the score itself: every note sounds at the reference pitch, except that C#4 is
//! played 18 cents flat, as in the engine's own report tests.

use std::f64::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use hindsight_app::present::format;
use hindsight_app::present::onset::{byline, note_fraction, spread_fraction};
use hindsight_core::{
    AggregateReport, AnalysisState, GroupStat, NoteKind, Rating, ReviewStatus, Score, ScoreId,
    Stat, TakeState,
};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::Test;
use crate::i18n::{ntr, tr};
use crate::import::{Fixture, descendants};
use crate::report::{all_text, find_named, has};
use crate::support::{self, TempDir};
use crate::ui::overview::{self, Overview};

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);
const RATE: u32 = 44_100;
const FLAT_C_SHARP_4: f64 = -18.0;

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "overview::groups_findings_marks_and_reference",
            groups_and_findings,
        ),
        Test::new("overview::unreviewed_notice_follows_the_status", unreviewed),
        Test::new(
            "overview::one_take_is_low_sample_without_findings",
            one_take,
        ),
        Test::new("overview::left_out_takes_are_counted_by_reason", left_out),
        Test::new(
            "overview::a_replaced_scores_takes_never_show",
            replaced_score_takes_never_show,
        ),
    ]
}

/// Cents from A4 = 440 Hz of the reference pitch of a written note (ADR 0006): equal temperament
/// plus 1.955 cents per fifth from A.
fn reference_cents(name: &str, alter: i32, midi: i32) -> f64 {
    let base = match name.chars().next().unwrap() {
        'F' => -1,
        'C' => 0,
        'G' => 1,
        'D' => 2,
        'A' => 3,
        'E' => 4,
        'B' => 5,
        other => panic!("not a note letter: {other}"),
    };
    f64::from(midi - 69) * 100.0 + 1.955 * f64::from(base + 7 * alter - 3)
}

/// A sine-with-partials rendering of the score's single notes at `qpm`, as 16-bit samples.
fn render(score: &Score, qpm: f64) -> Vec<i16> {
    const PARTIALS: [f64; 4] = [1.0, 0.6, 0.4, 0.3];
    let weight: f64 = PARTIALS.iter().sum();
    let lead = 0.6;
    let notes = score.notes.as_ref().unwrap();
    let events = &score.unfolded.as_ref().unwrap().events;
    let beat_s = 60.0 / qpm;

    let mut end = lead;
    let mut tones = Vec::new();
    for event in events {
        let note = notes.iter().find(|n| n.id == event.note_ids[0]).unwrap();
        if note.kind != NoteKind::Single {
            continue;
        }
        let start = lead + event.beat.to_f64() * beat_s;
        let length = note.duration.to_f64() * beat_s - 0.03;
        let mut cents = reference_cents(&note.pitch.name, note.pitch.alter, note.pitch.midi);
        if note.pitch.name == "C#4" {
            cents += FLAT_C_SHARP_4;
        }
        end = end.max(start + length);
        tones.push((start, length, 440.0 * (cents / 1200.0).exp2()));
    }

    let mut samples = vec![0f32; ((end + 0.6) * f64::from(RATE)) as usize];
    for (start, length, hz) in tones {
        let first = (start * f64::from(RATE)).ceil() as usize;
        let last = (((start + length) * f64::from(RATE)) as usize).min(samples.len());
        let (attack, release) = (0.02f64.min(length / 3.0), 0.04f64.min(length / 3.0));
        for (i, out) in samples.iter_mut().enumerate().take(last).skip(first) {
            let t = i as f64 / f64::from(RATE) - start;
            let level = (t / attack).min(1.0).min((length - t) / release).max(0.0);
            let tone: f64 = PARTIALS
                .iter()
                .enumerate()
                .map(|(k, a)| a * (TAU * hz * (k + 1) as f64 * t).sin())
                .sum();
            *out += (0.35 * level * tone / weight) as f32;
        }
    }
    samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
        .collect()
}

/// Writes mono 16-bit samples as a WAV file.
fn write_wav(path: &PathBuf, samples: &[i16]) {
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    for sample in samples {
        bytes.extend(sample.to_le_bytes());
    }
    fs::write(path, bytes).unwrap();
}

/// A window with the etude open, and the performances made for it.
struct Etude {
    fx: Fixture,
    score: ScoreId,
    dir: TempDir,
    made: usize,
}

impl Etude {
    /// Opens the etude in a window.
    fn new() -> Etude {
        let fx = Fixture::new();
        let summary = fx.open_with_defaults(&support::score("etude_marked.musicxml"));
        Etude {
            fx,
            score: summary.id,
            dir: TempDir::new("etude"),
            made: 0,
        }
    }

    /// The session behind the window.
    fn session(&self) -> &hindsight_app::session::Session {
        &self.fx.session.session
    }

    /// A performance of the etude at `qpm`, as a file.
    fn performance(&mut self, qpm: f64) -> PathBuf {
        let score = self.session().score(&self.score).unwrap();
        self.made += 1;
        let path = self.dir.path().join(format!("etude-{}.wav", self.made));
        write_wav(&path, &render(&score, qpm));
        path
    }

    /// Adds a take for each file through the window.
    fn add(&self, paths: &[PathBuf]) {
        self.fx.window.add_takes_paths(paths);
    }

    /// The takes of the etude, read from the engine.
    fn takes(&self) -> Vec<hindsight_core::Take> {
        self.session().engine().unwrap().takes(&self.score).unwrap()
    }

    /// Waits until every take that has media has been analysed, and the session has told the
    /// window.
    fn settle(&self, expected: usize) {
        let session = self.session();
        let done = support::run_until(ANALYSIS, || {
            let takes = self.takes();
            takes.len() == expected
                && !session.attaching()
                && session.polling.borrow().is_none()
                && takes.iter().all(|t| {
                    t.state == TakeState::Receiving
                        || session
                            .engine()
                            .unwrap()
                            .analyses(&t.id)
                            .unwrap()
                            .last()
                            .is_some_and(|a| {
                                matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed)
                            })
                })
        });
        assert!(done, "the analyses did not finish");
        support::settle();
    }

    /// The engine's aggregate report of the etude.
    fn aggregate(&self) -> AggregateReport {
        self.session()
            .engine()
            .unwrap()
            .aggregate_report(&self.score)
            .unwrap()
    }

    /// The Overview of the score page.
    fn overview(&self) -> &Overview {
        self.fx.window.score_page().overview()
    }
}

/// The rows of the group titled `title`: key and what it says below.
fn group_rows(overview: &Overview, title: &str) -> Vec<(String, String)> {
    let group = descendants(overview.widget().upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<adw::PreferencesGroup>().ok())
        .find(|g| g.title() == title)
        .unwrap_or_else(|| panic!("no group {title:?}"));
    descendants(group.upcast_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<adw::ActionRow>().ok())
        .map(|r| {
            (
                r.title().to_string(),
                r.subtitle().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// A take count with its unit, as the Overview words it.
fn takes_words(n: usize) -> String {
    ntr("{n} take", "{n} takes", n as u32).replace("{n}", &n.to_string())
}

/// Fills a subtitle template from `stat`.
fn stat_line(label: &str, stat: &Stat, mean: fn(f64) -> String, sd: fn(f64) -> String) -> String {
    label
        .replace("{mean}", &mean(stat.mean.unwrap()))
        .replace("{sd}", &stat.sd.map_or_else(|| sd(f64::NAN), sd))
        .replace("{n}", &format::n_label(stat.n))
}

/// The subtitle lines the Overview should show for a group: intonation, then the rhythm as
/// note fractions, then the milliseconds when the setting is on.
fn expected_subtitle(stat: &GroupStat, milliseconds: bool) -> String {
    let beats = &stat.rhythm_beats;
    let mut lines = vec![
        stat_line(
            &tr("Intonation: mean {mean}, sd {sd}, {n}"),
            &stat.intonation_cents,
            format::cents_text,
            format::cents_unsigned,
        ),
        tr("Rhythm: mean {mean}, sd {sd}, {n}")
            .replace("{mean}", &note_fraction(beats.mean.unwrap()).words)
            .replace(
                "{sd}",
                &beats.sd.map_or_else(
                    || format::cents_unsigned(f64::NAN),
                    |sd| spread_fraction(sd).words,
                ),
            )
            .replace("{n}", &format::n_label(beats.n)),
    ];
    if milliseconds {
        lines.push(stat_line(
            &tr("In milliseconds: mean {mean}, sd {sd}"),
            &stat.rhythm_ms,
            byline,
            format::ms_unsigned,
        ));
    }
    lines.join("\n")
}

/// Adds three performances at different tempi and waits until they are analysed.
fn three_takes(etude: &mut Etude) {
    let files: Vec<_> = [90.0, 96.0, 102.0]
        .into_iter()
        .map(|qpm| etude.performance(qpm))
        .collect();
    etude.add(&files);
    etude.settle(3);
}

/// Three takes give every grouping, the findings, the reference and the left-out notes.
fn groups_and_findings() {
    let mut etude = Etude::new();
    three_takes(&mut etude);
    let report = etude.aggregate();
    assert_eq!(report.included.len(), 3, "{:?}", report.excluded);
    assert!(etude.overview().shows_report());

    // Every grouping lists its groups with mean, sd and n.
    let g = &report.common.groups;
    for (title, stats) in [
        (tr("By pitch"), &g.by_pitch),
        (tr("By string"), &g.by_string),
        (tr("By position"), &g.by_position),
        (tr("By section"), &g.by_section),
        (tr("By subdivision"), &g.by_subdivision),
    ] {
        assert!(!stats.is_empty(), "{title}: the engine gave no groups");
        let rows = group_rows(etude.overview(), &title);
        assert_eq!(rows.len(), stats.len(), "{title}: {rows:?}");
        for (stat, (key, subtitle)) in stats.iter().zip(&rows) {
            assert_eq!(key, &stat.key, "{title}");
            assert_eq!(subtitle, &expected_subtitle(stat, false), "{title} {key}");
            assert!(!subtitle.contains(" ms"), "{subtitle}");
            assert!(subtitle.contains("sd "), "{subtitle}");
            assert!(subtitle.contains(&format::n_label(stat.intonation_cents.n)));
        }
    }

    // The milliseconds switch adds one line to each group, at once, and takes it away again.
    etude.session().set_show_milliseconds(true);
    support::settle();
    for (title, stats) in [
        (tr("By pitch"), &g.by_pitch),
        (tr("By string"), &g.by_string),
    ] {
        let rows = group_rows(etude.overview(), &title);
        for (stat, (key, subtitle)) in stats.iter().zip(&rows) {
            assert_eq!(subtitle, &expected_subtitle(stat, true), "{title} {key}");
        }
    }
    etude.session().set_show_milliseconds(false);
    support::settle();
    let rows = group_rows(etude.overview(), &tr("By pitch"));
    assert_eq!(rows[0].1, expected_subtitle(&g.by_pitch[0], false));

    let c_sharp = g.by_pitch.iter().find(|s| s.key == "C#4").unwrap();
    assert_eq!(c_sharp.intonation_cents.n, 30);
    let mean = c_sharp.intonation_cents.mean.unwrap();
    assert!(mean < -10.0, "C#4 is {mean} cents from the reference");

    // Findings read as patterns with their n, and only the engine's appear.
    let findings = &report.common.findings;
    assert!(
        findings.iter().any(|f| f.group.key == "C#4"),
        "no C#4 finding in {findings:?}"
    );
    let rows = group_rows(etude.overview(), &tr("Findings"));
    assert_eq!(rows.len(), findings.len(), "{rows:?}");
    for (finding, (text, detail)) in findings.iter().zip(&rows) {
        assert_eq!(text, &finding.text);
        assert!(text.contains("averages"), "{text}");
        assert!(text.contains(&format!("n={}", finding.n)), "{text}");
        assert!(detail.contains(&format::n_label(finding.n)), "{detail}");
        assert!(detail.contains(&takes_words(finding.takes)), "{detail}");
        assert!(finding.n >= 8 && finding.takes >= 2);
    }
    assert!(!has(
        &all_text(etude.overview().widget()),
        &tr("No findings")
    ));

    // Not low sample with three takes.
    assert!(!etude.overview().low_sample_banner().is_revealed());

    // Notes without string or fingering marks are left out of those groups.
    let score = etude.session().score(&etude.score).unwrap();
    let notes = score.notes.as_ref().unwrap();
    let without_string = notes.iter().filter(|n| n.string.is_none()).count();
    let without_position = notes.iter().filter(|n| n.position.is_none()).count();
    assert!(without_string > 0 && without_position > without_string);
    let exclusions = &report.common.grouping_exclusions;
    assert_eq!(exclusions.no_string_marking, 3 * without_string);
    assert_eq!(exclusions.no_position, 3 * without_position);
    let left_out = group_rows(etude.overview(), &tr("Left out"));
    let row = |title: &str| {
        left_out
            .iter()
            .find(|(t, _)| t == &tr(title))
            .unwrap_or_else(|| panic!("no row {title:?} in {left_out:?}"))
            .1
            .clone()
    };
    assert_eq!(
        row("Notes left out of the string groups"),
        (3 * without_string).to_string()
    );
    assert_eq!(
        row("Notes left out of the position groups"),
        (3 * without_position).to_string()
    );
    assert_eq!(row("No takes left out"), "");

    // The reference line, from the report.
    let reference = find_named(
        etude.overview().widget().upcast_ref(),
        overview::names::REFERENCE_ROW,
    )
    .and_downcast::<adw::ActionRow>()
    .expect("the reference row");
    assert_eq!(
        reference.title(),
        tr("Reference: {name} (version {version})")
            .replace("{name}", &report.common.reference.name)
            .replace("{version}", &report.common.reference.version.to_string())
    );
    let included = group_rows(etude.overview(), "")
        .into_iter()
        .find(|(t, _)| t == &tr("Takes included"));
    assert_eq!(
        included.map(|(_, v)| v),
        Some(
            tr("{included} of {total}")
                .replace("{included}", "3")
                .replace("{total}", &takes_words(3))
        )
    );
}

/// An unreviewed score shows the engine's notice until it is reviewed.
fn unreviewed() {
    let mut etude = Etude::new();
    three_takes(&mut etude);
    let report = etude.aggregate();

    // An unreviewed score carries the notice the engine wrote.
    assert_eq!(report.common.score_review_status, ReviewStatus::Unreviewed);
    let notice = report.common.unreviewed_notice.clone().expect("a notice");
    let banner = etude.overview().unreviewed_banner();
    assert!(banner.is_revealed());
    assert_eq!(banner.title(), notice);
    assert!(has(&all_text(etude.overview().widget()), &notice));

    etude
        .session()
        .set_review_status(&etude.score, ReviewStatus::Checked)
        .unwrap();
    support::settle();
    assert!(!etude.overview().unreviewed_banner().is_revealed());
    assert!(has(
        &all_text(etude.overview().widget()),
        &overview::review_status_text(ReviewStatus::Checked)
    ));
}

/// One take is a low sample with its n and no findings.
fn one_take() {
    let mut etude = Etude::new();
    let file = etude.performance(96.0);
    etude.add(&[file]);
    etude.settle(1);
    let report = etude.aggregate();

    // The report is marked low sample, with n and no findings.
    assert!(report.common.low_sample);
    assert!(report.common.findings.is_empty());
    let overview = etude.overview();
    assert!(overview.low_sample_banner().is_revealed());
    assert_eq!(overview.low_sample_banner().title(), tr("Low sample"));
    let findings = group_rows(overview, &tr("Findings"));
    assert_eq!(findings, [(tr("No findings"), String::new())]);
    let pitch = group_rows(overview, &tr("By pitch"));
    let c_sharp = pitch.iter().find(|(k, _)| k == "C#4").unwrap();
    assert!(c_sharp.1.contains(&format::n_label(10)), "{c_sharp:?}");
}

/// Checks the Left out group against the engine's counts.
///
/// `reasons` pairs each reason with its count, in the order of the engine's fields.
fn assert_left_out(etude: &Etude, reasons: [(&str, usize); 4]) {
    let report = etude.aggregate();
    let excluded = &report.excluded;
    let counts = [
        excluded.low_confidence,
        excluded.not_analysable,
        excluded.not_analysed,
        excluded.unrated,
    ];
    assert_eq!(counts, reasons.map(|(_, n)| n), "{excluded:?}");

    let rows = group_rows(etude.overview(), &tr("Left out"));
    for (reason, n) in reasons {
        let row = (tr(reason), takes_words(n));
        assert_eq!(rows.contains(&row), n > 0, "{reason}: {rows:?}");
    }
    assert!(!rows.iter().any(|(t, _)| t == &tr("No takes left out")));
}

/// Takes left out of the Overview are counted under their reasons.
fn left_out() {
    let mut etude = Etude::new();
    let session = etude.fx.session.session.clone();
    let silent = etude.dir.path().join("silent.wav");
    write_wav(&silent, &vec![0i16; RATE as usize / 2]);
    let files = vec![
        etude.performance(90.0),
        etude.performance(96.0),
        etude.performance(102.0),
        support::media("scale_g_major.m4a"),
        silent,
    ];
    etude.add(&files);
    etude.settle(5);
    session
        .engine()
        .unwrap()
        .create_take(&etude.score, None)
        .unwrap();
    session.refresh();
    support::settle();

    // A take of another piece, a silent one and one without a recording are left out, each
    // under its reason.
    let report = etude.aggregate();
    assert_eq!(report.included.len(), 3);
    assert_eq!(report.takes_total, 6);
    assert_left_out(
        &etude,
        [
            ("Low confidence", 1),
            ("Not analysable", 1),
            ("Not analysed yet", 1),
            ("Awaiting your rating", 0),
        ],
    );

    // With ear training on, takes the player has not rated wait for it. The engine counts each
    // take once, so the take without a recording is now one of them.
    session.set_ear_training(true).unwrap();
    let unrated = etude.performance(108.0);
    etude.add(&[unrated]);
    etude.settle(7);
    let takes = etude.takes();
    for take in takes[..5].iter().map(|t| &t.id) {
        session
            .engine()
            .unwrap()
            .set_rating(take, Rating::Average.as_str())
            .unwrap();
    }
    session.refresh();
    support::settle();

    assert_eq!(etude.aggregate().included.len(), 3);
    assert_left_out(
        &etude,
        [
            ("Low confidence", 1),
            ("Not analysable", 1),
            ("Not analysed yet", 0),
            ("Awaiting your rating", 2),
        ],
    );
    let included = group_rows(etude.overview(), "")
        .into_iter()
        .find(|(t, _)| t == &tr("Takes included"))
        .unwrap();
    assert!(included.1.starts_with("3 of"), "{included:?}");
}

/// The Overview follows the loaded score: once another replaces it, none of the old takes show.
fn replaced_score_takes_never_show() {
    let mut etude = Etude::new();
    let files = vec![
        etude.performance(90.0),
        etude.performance(96.0),
        etude.performance(102.0),
    ];
    etude.add(&files);
    etude.settle(3);
    let shown = all_text(etude.overview().widget());
    assert!(has(&shown, &tr("Takes included")), "{shown:?}");

    let other = etude
        .fx
        .open_replacing(&support::score("scale_g_major.musicxml"));
    support::settle();
    let page = etude.fx.window.score_page();
    assert_eq!(page.score(), Some(other.id.clone()));
    assert!(page.take_rows().is_empty());
    let shown = all_text(page.overview().widget());
    assert!(!has(&shown, &tr("Takes included")), "{shown:?}");
    assert!(
        etude
            .session()
            .engine()
            .unwrap()
            .aggregate_report(&etude.score)
            .is_err(),
        "the old score is gone from the engine"
    );
}
