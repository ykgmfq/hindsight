//! Grouping of per-note deviations (ADR 0009, FR-015).
//!
//! The samples are the [`ReportNote`]s of one take report, or of every included take of an
//! aggregate. Notes left out of the string or position groups are counted in
//! [`GroupingExclusions`].
//!
//! - A wrong-pitch note has no `deviation_cents`, so it counts for rhythm only.
//! - A note with neither figure (a wrong-pitch note outside any rhythm fit) is in no group and is
//!   not counted in the exclusions.

use crate::score::model::Step;
use crate::types::{GroupStat, GroupingExclusions, Groups, ReportNote, Stat};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The five groupings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dimension {
    Pitch,
    String,
    Position,
    Section,
    Subdivision,
}

impl Dimension {
    pub const ALL: [Dimension; 5] = [
        Dimension::Pitch,
        Dimension::String,
        Dimension::Position,
        Dimension::Section,
        Dimension::Subdivision,
    ];

    /// The name used in `Finding.group.dimension`.
    pub fn name(self) -> &'static str {
        match self {
            Dimension::Pitch => "pitch",
            Dimension::String => "string",
            Dimension::Position => "position",
            Dimension::Section => "section",
            Dimension::Subdivision => "subdivision",
        }
    }
}

/// One measured note and the take it came from (an index that is only compared for equality).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sample<'a> {
    pub take: usize,
    pub note: &'a ReportNote,
}

/// What findings need to know about one figure of a group.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Facts {
    /// Sample count.
    pub n: usize,
    /// Takes that contributed a sample.
    pub takes: usize,
    pub mean: Option<f64>,
    pub se: Option<f64>,
    /// The string most samples were played on, and how many were.
    pub top_string: Option<(u8, usize)>,
    /// Samples played after a shift.
    pub after_shift: usize,
}

/// One group with the facts behind both its figures.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupDetail {
    pub dimension: Dimension,
    pub key: String,
    pub intonation: Facts,
    pub rhythm: Facts,
}

/// The result of grouping.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grouped {
    pub groups: Groups,
    pub exclusions: GroupingExclusions,
    /// Every group of every dimension, in the order of [`Dimension::ALL`] and then group order.
    pub details: Vec<GroupDetail>,
}

/// Summary statistics. The standard deviation is the sample one (n - 1), so it and the standard
/// error are `None` below two samples; everything is `None` for no samples.
pub(crate) fn stat(values: &[f64]) -> Stat {
    let n = values.len();
    if n == 0 {
        return Stat {
            n,
            mean: None,
            median: None,
            sd: None,
            se: None,
        };
    }
    let mean = values.iter().sum::<f64>() / n as f64;
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    let (sd, se) = if n >= 2 {
        let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
        let sd = var.sqrt();
        (Some(sd), Some(sd / (n as f64).sqrt()))
    } else {
        (None, None)
    };
    Stat {
        n,
        mean: Some(mean),
        median: Some(median),
        sd,
        se,
    }
}

/// The string's name on the cello (1 = A, 2 = D, 3 = G, 4 = C), used as the `by_string` key.
pub(crate) fn string_name(string: u8) -> String {
    match string {
        1 => "A".to_string(),
        2 => "D".to_string(),
        3 => "G".to_string(),
        4 => "C".to_string(),
        n => n.to_string(),
    }
}

/// Samples of one kind (intonation or rhythm) collected for one group.
#[derive(Default)]
struct KindAcc {
    values: Vec<f64>,
    takes: BTreeSet<usize>,
    strings: BTreeMap<u8, usize>,
    after_shift: usize,
}

impl KindAcc {
    /// Count one sample with the given value.
    fn add(&mut self, s: &Sample<'_>, value: f64) {
        self.values.push(value);
        self.takes.insert(s.take);
        if let Some(string) = s.note.string {
            *self.strings.entry(string).or_insert(0) += 1;
        }
        if s.note.after_shift {
            self.after_shift += 1;
        }
    }

    /// The statistics of the collected samples; ties for the most frequent string go to the lowest.
    fn facts(&self) -> Facts {
        let st = stat(&self.values);
        // Most frequent string, the lowest number on a tie.
        let top_string = self
            .strings
            .iter()
            .fold(None, |best: Option<(u8, usize)>, (&k, &c)| match best {
                Some((_, bc)) if bc >= c => best,
                _ => Some((k, c)),
            });
        Facts {
            n: st.n,
            takes: self.takes.len(),
            mean: st.mean,
            se: st.se,
            top_string,
            after_shift: self.after_shift,
        }
    }
}

/// Everything collected for one group.
#[derive(Default)]
struct Acc {
    intonation: KindAcc,
    rhythm: KindAcc,
    /// The per-note beats values of the same samples as `rhythm`; findings read milliseconds only.
    rhythm_beats: Vec<f64>,
    takes: BTreeSet<usize>,
}

/// The group key of a note in a dimension, or `None` when the note is left out of it.
fn key_of(dimension: Dimension, note: &ReportNote) -> Option<String> {
    match dimension {
        Dimension::Pitch => Some(note.pitch.clone()),
        Dimension::String => note.string.map(string_name),
        Dimension::Position => note.position.clone(),
        Dimension::Section => Some(note.section_id.clone()),
        Dimension::Subdivision => Some(note.subdivision.clone()),
    }
}

/// MIDI number of a spelling such as `C#4` or `Bb2`.
fn midi_of(pitch: &str) -> Option<i32> {
    let mut chars = pitch.chars();
    let step = match chars.next()? {
        'C' => Step::C,
        'D' => Step::D,
        'E' => Step::E,
        'F' => Step::F,
        'G' => Step::G,
        'A' => Step::A,
        'B' => Step::B,
        _ => return None,
    };
    let rest = chars.as_str();
    let alter_len = rest.chars().take_while(|c| matches!(c, '#' | 'b')).count();
    let (acc, octave) = rest.split_at(alter_len);
    let alter: i32 = acc.chars().map(|c| if c == '#' { 1 } else { -1 }).sum();
    let octave: i32 = octave.parse().ok()?;
    Some(12 * (octave + 1) + step.semitone() + alter)
}

/// Position names in playing order: open, half, I, II, II-ext, III, ..., thumb.
fn position_rank(name: &str) -> (u32, String) {
    const ROMAN: [&str; 12] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
    ];
    let rank = match name {
        "open" => 0,
        "half" => 1,
        "thumb" => 1000,
        other => {
            let (base, ext) = match other.strip_suffix("-ext") {
                Some(b) => (b, 1),
                None => (other, 0),
            };
            match ROMAN.iter().position(|r| *r == base) {
                Some(i) => 2 + 2 * i as u32 + ext,
                None => 999,
            }
        }
    };
    (rank, name.to_string())
}

/// `s2` before `s10`.
fn natural_key(s: &str) -> (String, u64, String) {
    let digits = s.chars().rev().take_while(char::is_ascii_digit).count();
    let (prefix, number) = s.split_at(s.len() - digits);
    (
        prefix.to_string(),
        number.parse().unwrap_or(0),
        s.to_string(),
    )
}

/// Position of a subdivision name in the display order; unknown names sort last.
fn subdivision_rank(name: &str) -> usize {
    ["beat", "1/2", "1/4", "3/4", "1/3", "2/3", "other"]
        .iter()
        .position(|s| *s == name)
        .unwrap_or(7)
}

/// A total order on the keys of a dimension.
fn order(dimension: Dimension, a: &str, b: &str) -> std::cmp::Ordering {
    match dimension {
        Dimension::Pitch => {
            (midi_of(a).unwrap_or(i32::MAX), a).cmp(&(midi_of(b).unwrap_or(i32::MAX), b))
        }
        Dimension::String => {
            let rank = |s: &str| "ADGC".find(s).unwrap_or(4);
            (rank(a), a).cmp(&(rank(b), b))
        }
        Dimension::Position => position_rank(a).cmp(&position_rank(b)),
        Dimension::Section => natural_key(a).cmp(&natural_key(b)),
        Dimension::Subdivision => (subdivision_rank(a), a).cmp(&(subdivision_rank(b), b)),
    }
}

/// Group `samples` (ADR 0009). See the module documentation for what is left out.
pub(crate) fn compute(samples: &[Sample<'_>]) -> Grouped {
    let mut exclusions = GroupingExclusions::default();
    let mut tables: Vec<HashMap<String, Acc>> =
        Dimension::ALL.iter().map(|_| HashMap::new()).collect();

    for s in samples {
        let n = s.note;
        if n.deviation_cents.is_none() && n.onset_deviation_ms.is_none() {
            continue;
        }
        if n.string.is_none() {
            exclusions.no_string_marking += 1;
        }
        if n.position.is_none() {
            exclusions.no_position += 1;
        }
        for (table, dimension) in tables.iter_mut().zip(Dimension::ALL) {
            let Some(key) = key_of(dimension, n) else {
                continue;
            };
            let acc = table.entry(key).or_default();
            acc.takes.insert(s.take);
            if let Some(v) = n.deviation_cents {
                acc.intonation.add(s, v);
            }
            if let Some(v) = n.onset_deviation_ms {
                acc.rhythm.add(s, v);
            }
            if let Some(v) = n.onset_deviation_beats {
                acc.rhythm_beats.push(v);
            }
        }
    }

    let mut details = Vec::new();
    let mut lists: Vec<Vec<GroupStat>> = Vec::new();
    for (table, dimension) in tables.into_iter().zip(Dimension::ALL) {
        let mut entries: Vec<(String, Acc)> = table.into_iter().collect();
        entries.sort_by(|a, b| order(dimension, &a.0, &b.0));
        let mut list = Vec::new();
        for (key, acc) in entries {
            list.push(GroupStat {
                key: key.clone(),
                intonation_cents: stat(&acc.intonation.values),
                rhythm_ms: stat(&acc.rhythm.values),
                rhythm_beats: stat(&acc.rhythm_beats),
                takes: acc.takes.len(),
            });
            details.push(GroupDetail {
                dimension,
                key,
                intonation: acc.intonation.facts(),
                rhythm: acc.rhythm.facts(),
            });
        }
        lists.push(list);
    }
    let mut lists = lists.into_iter();
    let mut next = || lists.next().unwrap_or_default();
    Grouped {
        groups: Groups {
            by_pitch: next(),
            by_string: next(),
            by_position: next(),
            by_section: next(),
            by_subdivision: next(),
        },
        exclusions,
        details,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::types::{MatchStatus, Rational};

    /// A report note for the tests in this module and its siblings.
    pub(crate) fn note(pitch: &str, dev: Option<f64>, ms: Option<f64>) -> ReportNote {
        ReportNote {
            note_id: "n".into(),
            pitch: pitch.into(),
            measure_number: "1".into(),
            beat: Rational::new(0, 1),
            section_id: "s1".into(),
            pass: 1,
            string: None,
            position: None,
            subdivision: "beat".into(),
            status: if dev.is_some() {
                MatchStatus::Correct
            } else {
                MatchStatus::WrongPitch
            },
            deviation_cents: dev,
            onset_deviation_ms: ms,
            onset_deviation_beats: None,
            after_shift: false,
            attempt: 1,
        }
    }

    /// One sample per note, all from the same take.
    fn samples<'a>(notes: &'a [ReportNote]) -> Vec<Sample<'a>> {
        notes.iter().map(|note| Sample { take: 0, note }).collect()
    }

    /// True when `a` is present and equals `b` within rounding.
    fn near(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn stat_of_known_values() {
        let s = stat(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
        assert_eq!(s.n, 8);
        assert!(near(s.mean, 5.0));
        assert!(near(s.median, 4.5));
        // sample sd: sqrt(32 / 7)
        assert!(near(s.sd, (32.0f64 / 7.0).sqrt()));
        assert!(near(s.se, (32.0f64 / 7.0).sqrt() / 8.0f64.sqrt()));
    }

    #[test]
    fn stat_edge_cases() {
        let none = stat(&[]);
        assert_eq!(
            (none.n, none.mean, none.median, none.sd, none.se),
            (0, None, None, None, None)
        );
        let one = stat(&[-3.0]);
        assert_eq!(one.n, 1);
        assert!(near(one.mean, -3.0) && near(one.median, -3.0));
        assert_eq!((one.sd, one.se), (None, None));
        assert!(near(stat(&[1.0, 2.0, 10.0]).median, 2.0));
    }

    #[test]
    fn groups_have_known_mean_n_and_se() {
        let notes: Vec<ReportNote> = [-20.0, -18.0, -16.0, -18.0]
            .iter()
            .map(|d| note("C#4", Some(*d), Some(10.0)))
            .chain([note("D4", Some(5.0), Some(-4.0))])
            .collect();
        let g = compute(&samples(&notes));
        let keys: Vec<&str> = g.groups.by_pitch.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["C#4", "D4"], "pitch order is ascending");
        let c = &g.groups.by_pitch[0];
        assert_eq!(c.intonation_cents.n, 4);
        assert!(near(c.intonation_cents.mean, -18.0));
        // sd = sqrt(8/3), se = sd / 2
        let sd = (8.0f64 / 3.0).sqrt();
        assert!(near(c.intonation_cents.sd, sd));
        assert!(near(c.intonation_cents.se, sd / 2.0));
        assert_eq!(c.rhythm_ms.n, 4);
        assert!(near(c.rhythm_ms.mean, 10.0));
        assert!(near(c.rhythm_ms.sd, 0.0));
        assert_eq!(c.takes, 1);
        let d = &g.groups.by_pitch[1];
        assert_eq!((d.intonation_cents.n, d.rhythm_ms.n), (1, 1));
        assert_eq!(d.intonation_cents.sd, None);
    }

    #[test]
    fn rhythm_beats_is_computed_over_the_per_note_values() {
        // Equal milliseconds at different local tempi give different beats; the group's beats
        // statistics follow the notes, not a conversion of the milliseconds.
        let mut notes: Vec<ReportNote> = [0.01, 0.02, 0.06]
            .iter()
            .map(|b| {
                let mut n = note("C4", Some(1.0), Some(10.0));
                n.onset_deviation_beats = Some(*b);
                n
            })
            .collect();
        // Pitch measured, rhythm not: adds to neither rhythm statistic.
        notes.push(note("C4", Some(2.0), None));
        let g = compute(&samples(&notes));
        let c = &g.groups.by_pitch[0];
        assert_eq!((c.rhythm_ms.n, c.rhythm_beats.n), (3, 3));
        assert!(near(c.rhythm_ms.mean, 10.0) && near(c.rhythm_ms.sd, 0.0));
        assert!(near(c.rhythm_beats.mean, 0.03));
        assert!(near(c.rhythm_beats.median, 0.02));
        let sd = (((0.02f64).powi(2) + (0.01f64).powi(2) + (0.03f64).powi(2)) / 2.0).sqrt();
        assert!(near(c.rhythm_beats.sd, sd));
        assert!(near(c.rhythm_beats.se, sd / 3.0f64.sqrt()));
        // A group with no rhythm figure at all has an empty statistic.
        let g = compute(&samples(&notes[3..]));
        assert_eq!(g.groups.by_pitch[0].rhythm_beats.n, 0);
        assert_eq!(g.groups.by_pitch[0].rhythm_beats.mean, None);
    }

    #[test]
    fn notes_without_string_or_position_are_excluded_and_counted() {
        let mut marked = note("A3", Some(1.0), Some(1.0));
        marked.string = Some(1);
        marked.position = Some("I".into());
        let plain = note("B3", Some(2.0), Some(2.0));
        let mut string_only = note("C4", Some(3.0), Some(3.0));
        string_only.string = Some(2);
        let notes = [marked, plain, string_only];
        let g = compute(&samples(&notes));
        assert_eq!(g.exclusions.no_string_marking, 1);
        assert_eq!(g.exclusions.no_position, 2);
        let by_string: Vec<_> = g
            .groups
            .by_string
            .iter()
            .map(|s| (s.key.as_str(), s.intonation_cents.n))
            .collect();
        assert_eq!(by_string, [("A", 1), ("D", 1)]);
        assert_eq!(g.groups.by_position.len(), 1);
        // Still in pitch, section and subdivision groups.
        assert_eq!(g.groups.by_pitch.len(), 3);
        assert_eq!(g.groups.by_section[0].intonation_cents.n, 3);
        assert_eq!(g.groups.by_subdivision[0].intonation_cents.n, 3);
    }

    #[test]
    fn wrong_pitch_notes_count_for_rhythm_only() {
        let notes = [
            note("C4", Some(-6.0), Some(10.0)),
            note("C4", None, Some(30.0)),
            note("C4", None, None),
        ];
        let g = compute(&samples(&notes));
        let c = &g.groups.by_pitch[0];
        assert_eq!((c.intonation_cents.n, c.rhythm_ms.n), (1, 2));
        assert!(near(c.rhythm_ms.mean, 20.0));
        assert!(near(c.intonation_cents.mean, -6.0));
        // The note with no figure at all is in no group and not in the exclusions.
        assert_eq!(g.exclusions.no_string_marking, 2);
    }

    #[test]
    fn takes_are_counted_per_group() {
        let a = note("C4", Some(1.0), None);
        let b = note("C4", Some(3.0), None);
        let s = [
            Sample { take: 0, note: &a },
            Sample { take: 3, note: &b },
            Sample { take: 3, note: &b },
        ];
        let g = compute(&s);
        assert_eq!(g.groups.by_pitch[0].takes, 2);
        assert_eq!(g.details[0].intonation.takes, 2);
        assert_eq!(g.details[0].intonation.n, 3);
        assert_eq!(g.details[0].rhythm.n, 0);
    }

    #[test]
    fn group_order_is_musical_and_deterministic() {
        let mk = |pitch: &str, string: u8, pos: &str, sec: &str, sub: &str| {
            let mut n = note(pitch, Some(0.0), Some(0.0));
            n.string = Some(string);
            n.position = Some(pos.into());
            n.section_id = sec.into();
            n.subdivision = sub.into();
            n
        };
        let notes = [
            mk("Bb2", 4, "III", "s10", "other"),
            mk("C#4", 1, "II-ext", "s2", "1/3"),
            mk("C4", 2, "II", "s1", "1/2"),
            mk("C2", 3, "open", "s9", "beat"),
            mk("D4", 1, "thumb", "s3", "1/4"),
            mk("E4", 1, "half", "s4", "3/4"),
            mk("F4", 1, "IV", "s5", "2/3"),
        ];
        let g = compute(&samples(&notes));
        let keys = |l: &Vec<GroupStat>| l.iter().map(|s| s.key.clone()).collect::<Vec<_>>();
        assert_eq!(
            keys(&g.groups.by_pitch),
            ["C2", "Bb2", "C4", "C#4", "D4", "E4", "F4"]
        );
        assert_eq!(keys(&g.groups.by_string), ["A", "D", "G", "C"]);
        assert_eq!(
            keys(&g.groups.by_position),
            ["open", "half", "II", "II-ext", "III", "IV", "thumb"]
        );
        assert_eq!(
            keys(&g.groups.by_section),
            ["s1", "s2", "s3", "s4", "s5", "s9", "s10"]
        );
        assert_eq!(
            keys(&g.groups.by_subdivision),
            ["beat", "1/2", "1/4", "3/4", "1/3", "2/3", "other"]
        );
        assert_eq!(g, compute(&samples(&notes)));
    }

    #[test]
    fn facts_track_strings_and_shifts() {
        let mut notes = Vec::new();
        for i in 0..5 {
            let mut n = note("C#4", Some(-18.0), None);
            n.string = Some(1);
            n.after_shift = i < 3;
            notes.push(n);
        }
        let mut other = note("C#4", Some(-18.0), None);
        other.string = Some(2);
        notes.push(other);
        let g = compute(&samples(&notes));
        let f = &g.details[0].intonation;
        assert_eq!((f.n, f.top_string, f.after_shift), (6, Some((1, 5)), 3));
    }
}
