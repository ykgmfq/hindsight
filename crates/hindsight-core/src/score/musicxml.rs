//! The MusicXML (partwise) parser (FR-003).
//!
//! Reads one part into the score model and the written notation, with exact rational time.
//! `roxmltree` never fetches the DTD (`allow_dtd` only lets it skip over the DOCTYPE that real
//! MusicXML files carry).

use super::consistency::MeasureVoices;
use super::markings;
use super::model::*;
use super::notation::*;
use crate::error::{Error, ErrorKind, Result};
use crate::types::{Rational, ReviewStatus};
use num_rational::Ratio;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, HashMap};

/// Marks that decide where sections begin (ADR 0009).
#[derive(Debug, Clone, Default)]
pub(crate) struct MeasureMarks {
    pub rehearsal: Option<String>,
    pub title: Option<String>,
}

/// The result of parsing one part.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub title: String,
    /// The OMR tool and its version, for a converted score.
    pub omr: Option<(String, String)>,
    /// The first `<encoding><software>`.
    pub software: Option<String>,
    pub review_status: Option<ReviewStatus>,
    pub part: PartInfo,
    pub measures: Vec<Measure>,
    pub marks: Vec<MeasureMarks>,
    pub notes: Vec<ScoreNote>,
    pub voices: Vec<MeasureVoices>,
    pub notation: Vec<NotationMeasure>,
}

/// Exact time in quarter notes.
type Q = Ratio<i64>;

/// An `invalid_score` error that names `file`.
fn bad(file: &str, why: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::InvalidScore, format!("{file}: {why}"))
}

/// The first child element called `name`.
fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

/// The trimmed text of the first child element called `name`.
fn child_text<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(n, name).and_then(|c| c.text()).map(str::trim)
}

/// True when `n` has a child element called `name`.
fn has_child(n: Node<'_, '_>, name: &str) -> bool {
    child(n, name).is_some()
}

/// The value of `<attributes><clef>`; `None` for signs the notation does not draw.
fn read_clef(a: Node<'_, '_>) -> Option<Clef> {
    // A cello part has one staff, so a clef for another staff is not ours.
    let c = a.children().find(|c| {
        c.is_element()
            && c.tag_name().name() == "clef"
            && c.attribute("number").is_none_or(|n| n == "1")
    })?;
    let sign = match child_text(c, "sign")? {
        "G" => ClefSign::G,
        "F" => ClefSign::F,
        "C" => ClefSign::C,
        _ => return None,
    };
    let line = child_text(c, "line")
        .and_then(|l| l.parse().ok())
        .unwrap_or(match sign {
            ClefSign::G => 2,
            ClefSign::F => 4,
            ClefSign::C => 3,
        });
    let octave_change = child_text(c, "clef-octave-change")
        .and_then(|o| o.parse().ok())
        .unwrap_or(0);
    Some(Clef {
        sign,
        line,
        octave_change,
    })
}

/// The element's beams, lowest level first.
fn read_beams(n: Node<'_, '_>) -> Vec<Beam> {
    let mut beams: Vec<Beam> = n
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "beam")
        .filter_map(|b| {
            let kind = match b.text()?.trim() {
                "begin" => BeamKind::Begin,
                "continue" => BeamKind::Continue,
                "end" => BeamKind::End,
                "forward hook" => BeamKind::ForwardHook,
                "backward hook" => BeamKind::BackwardHook,
                _ => return None,
            };
            let level = b
                .attribute("number")
                .and_then(|l| l.parse().ok())
                .unwrap_or(1);
            Some(Beam { level, kind })
        })
        .collect();
    beams.sort_by_key(|b| b.level);
    beams
}

/// The tuplet ratio from `<time-modification>`, with the bracket ends from `<tuplet>`.
fn read_tuplet(n: Node<'_, '_>) -> Option<Tuplet> {
    let tm = child(n, "time-modification")?;
    let actual = child_text(tm, "actual-notes")?.parse().ok()?;
    let normal = child_text(tm, "normal-notes")?.parse().ok()?;
    let bracket = |kind: &str| {
        n.descendants().any(|d| {
            d.is_element() && d.tag_name().name() == "tuplet" && d.attribute("type") == Some(kind)
        })
    };
    Some(Tuplet {
        actual,
        normal,
        bracket_start: bracket("start"),
        bracket_stop: bracket("stop"),
    })
}

/// The element a `<note>` contributes to the notation, before any head is added.
fn element_of(
    n: Node<'_, '_>,
    voice: &str,
    start: Q,
    dur: Q,
    kind: ElementKind,
    whole_measure: bool,
) -> NotationElement {
    NotationElement {
        voice: voice.to_string(),
        offset: Rational(start),
        duration: Rational(dur),
        kind,
        whole_measure,
        note_type: child_text(n, "type").and_then(NoteType::parse),
        dots: n
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "dot")
            .count() as u32,
        tuplet: read_tuplet(n),
        grace: child(n, "grace").map(|g| Grace {
            slash: g.attribute("slash") == Some("yes"),
        }),
        stem: match child_text(n, "stem") {
            Some("up") => Some(Stem::Up),
            Some("down") => Some(Stem::Down),
            Some("none") => Some(Stem::None),
            _ => None,
        },
        beams: read_beams(n),
        heads: Vec::new(),
    }
}

/// What the current measure has contributed to the notation so far.
#[derive(Default)]
struct MeasureNotation {
    /// Changes at the measure start.
    attributes: Attributes,
    mid_attributes: Vec<MidAttributes>,
    elements: Vec<NotationElement>,
    /// The element a following `<chord/>` note joins.
    last_chord: Option<usize>,
}

/// `into` with every field `from` sets.
fn merge_attributes(into: &mut Attributes, from: Attributes) {
    into.clef = from.clef.or(into.clef);
    into.key = from.key.or(into.key.take());
    into.time = from.time.or(into.time);
}

/// The `<transpose>` values of the part.
#[derive(Debug, Clone, Copy, Default)]
struct Transpose {
    diatonic: i32,
    chromatic: i32,
    octave_change: i32,
}

/// The pitch of a note after applying the part's transposition.
fn apply_transpose(step: Step, alter: i32, octave: i32, t: Transpose) -> Pitch {
    if t.diatonic == 0 && t.chromatic == 0 && t.octave_change == 0 {
        return Pitch::new(step, alter, octave);
    }
    const STEPS: [Step; 7] = [
        Step::C,
        Step::D,
        Step::E,
        Step::F,
        Step::G,
        Step::A,
        Step::B,
    ];
    let idx = STEPS.iter().position(|s| *s == step).unwrap_or(0) as i32 + 7 * octave;
    let new_idx = idx + t.diatonic + 7 * t.octave_change;
    let new_step = STEPS[new_idx.rem_euclid(7) as usize];
    let new_octave = new_idx.div_euclid(7);
    let old_midi = 12 * (octave + 1) + step.semitone() + alter;
    let new_midi = old_midi + t.chromatic + 12 * t.octave_change;
    let new_alter = new_midi - (12 * (new_octave + 1) + new_step.semitone());
    Pitch::new(new_step, new_alter, new_octave)
}

/// Words that are tempo, expression or navigation text and never a section title (ADR 0009).
const KNOWN_TERMS: &[&str] = &[
    "allegro",
    "allegretto",
    "andante",
    "andantino",
    "adagio",
    "largo",
    "larghetto",
    "lento",
    "presto",
    "prestissimo",
    "vivace",
    "moderato",
    "grave",
    "maestoso",
    "tempo",
    "a tempo",
    "rit",
    "rit.",
    "ritardando",
    "rallentando",
    "accel",
    "accel.",
    "accelerando",
    "dolce",
    "cantabile",
    "espressivo",
    "legato",
    "staccato",
    "marcato",
    "pizz",
    "pizz.",
    "pizzicato",
    "arco",
    "con",
    "sul",
    "sempre",
    "poco",
    "molto",
    "cresc",
    "cresc.",
    "crescendo",
    "dim",
    "dim.",
    "diminuendo",
    "decresc.",
    "piano",
    "forte",
    "mezzo",
    "p",
    "f",
    "mp",
    "mf",
    "pp",
    "ff",
    "sfz",
    "tutti",
    "solo",
    "fine",
    "d.c.",
    "d.s.",
    "da capo",
    "dal segno",
    "to coda",
    "coda",
    "segno",
    "rubato",
    "simile",
    "senza",
    "tranquillo",
    "agitato",
    "animato",
];

/// True when `text` is empty or starts with a known tempo, expression or navigation term.
fn is_known_term(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return true;
    }
    KNOWN_TERMS.iter().any(|k| {
        t == *k
            || t.starts_with(&format!("{k} "))
            || t.starts_with(&format!("{k}."))
            || t.starts_with(&format!("{k},"))
    })
}

/// Read a `<barline>` element.
fn parse_barline(n: Node<'_, '_>) -> Barline {
    let style = child_text(n, "bar-style").map(str::to_string);
    let repeat = child(n, "repeat").and_then(|r| {
        let direction = match r.attribute("direction")? {
            "forward" => RepeatDirection::Forward,
            "backward" => RepeatDirection::Backward,
            _ => return None,
        };
        Some(RepeatMark {
            direction,
            times: r.attribute("times").and_then(|t| t.trim().parse().ok()),
        })
    });
    let ending = child(n, "ending").and_then(|e| {
        let numbers: Vec<u32> = e
            .attribute("number")?
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        let kind = match e.attribute("type")? {
            "start" => EndingType::Start,
            "stop" => EndingType::Stop,
            "discontinue" => EndingType::Discontinue,
            _ => return None,
        };
        Some(EndingMark { numbers, kind })
    });
    Barline {
        style,
        repeat,
        ending,
    }
}

/// A part of the score as listed in the part list.
struct PartCandidate {
    id: String,
    name: String,
    instruments: Vec<String>,
}

/// True when the part or one of its instruments is named like a cello.
fn is_cello(c: &PartCandidate) -> bool {
    let hit = |s: &str| {
        let s = s.trim().to_lowercase();
        s.contains("cello")
            || s.contains("violoncel")
            || s == "vc"
            || s.starts_with("vc.")
            || s.starts_with("vc ")
    };
    hit(&c.name) || c.instruments.iter().any(|i| hit(i))
}

/// The part to read: the requested one, else the only cello part.
///
/// # Errors
///
/// `invalid_argument` for an unknown requested part, `invalid_score` when the score has no
/// parts, and `ambiguous_part` when not exactly one of several parts looks like the cello.
fn select_part<'a>(
    candidates: &'a [PartCandidate],
    requested: Option<&str>,
    file: &str,
) -> Result<&'a PartCandidate> {
    let listing = || -> serde_json::Value {
        serde_json::Value::Array(
            candidates
                .iter()
                .map(|c| serde_json::json!({ "id": c.id, "name": c.name }))
                .collect(),
        )
    };
    if let Some(id) = requested {
        return candidates.iter().find(|c| c.id == id).ok_or_else(|| {
            Error::with_detail(
                ErrorKind::InvalidArgument,
                format!("{file} has no part with id {id:?} (part_id)"),
                serde_json::json!({ "parts": listing() }),
            )
        });
    }
    match candidates {
        [] => Err(bad(file, "the score declares no parts")),
        [only] => Ok(only),
        many => {
            let cellos: Vec<_> = many.iter().filter(|c| is_cello(c)).collect();
            if cellos.len() == 1 {
                Ok(cellos[0])
            } else {
                let names: Vec<String> = many
                    .iter()
                    .map(|c| format!("{} ({:?})", c.id, c.name))
                    .collect();
                Err(Error::with_detail(
                    ErrorKind::AmbiguousPart,
                    format!(
                        "{file} has {} parts and none can be identified as the cello: {}; pass part_id to choose one",
                        many.len(),
                        names.join(", ")
                    ),
                    serde_json::json!({ "parts": listing() }),
                ))
            }
        }
    }
}

/// The text of `<identification><miscellaneous>`'s field called `name`.
fn misc_field<'a>(root: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(root, "identification")
        .and_then(|i| child(i, "miscellaneous"))?
        .children()
        .find(|c| c.tag_name().name() == "miscellaneous-field" && c.attribute("name") == Some(name))
        .map(|c| c.text().unwrap_or("").trim())
}

/// The program that wrote the file, as `<encoding><software>` names it first.
fn read_software(root: Node<'_, '_>) -> Option<String> {
    child(root, "identification")
        .and_then(|i| child(i, "encoding"))
        .and_then(|e| child_text(e, "software"))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The OMR tool and version the file names; one without the other is an error.
fn read_omr(root: Node<'_, '_>, file: &str) -> Result<Option<(String, String)>> {
    let tool = misc_field(root, "omr-tool");
    let version = misc_field(root, "omr-tool-version");
    match (tool, version) {
        (None, None) => Ok(None),
        (Some(t), Some(v)) if !t.is_empty() && !v.is_empty() => {
            Ok(Some((t.to_string(), v.to_string())))
        }
        _ => Err(bad(
            file,
            "the fields omr-tool and omr-tool-version must both be present and non-empty",
        )),
    }
}

/// The review status the file records, if any.
fn read_review_status(root: Node<'_, '_>, file: &str) -> Result<Option<ReviewStatus>> {
    misc_field(root, "reviewed-by")
        .map(|s| {
            s.parse().map_err(|_| {
                bad(
                    file,
                    format!("the field reviewed-by must be none, agent or human, found {s:?}"),
                )
            })
        })
        .transpose()
}

/// Parse a partwise MusicXML document and read the cello part.
///
/// `file` names the document in error messages.
pub(crate) fn parse(
    xml: &str,
    fallback_title: &str,
    part_id: Option<&str>,
    file: &str,
) -> Result<Parsed> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let opts = ParsingOptions {
        allow_dtd: true,
        nodes_limit: 4_000_000,
    };
    let doc = Document::parse_with_options(xml, opts)
        .map_err(|e| bad(file, format!("is not well-formed XML ({e})")))?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "score-partwise" => {}
        "score-timewise" => {
            return Err(bad(
                file,
                "timewise MusicXML is not supported; export it as partwise",
            ));
        }
        other => {
            return Err(bad(
                file,
                format!("is not MusicXML (root element is <{other}>)"),
            ));
        }
    }

    let title = child(root, "work")
        .and_then(|w| child_text(w, "work-title"))
        .filter(|t| !t.is_empty())
        .or_else(|| child_text(root, "movement-title").filter(|t| !t.is_empty()))
        .unwrap_or(fallback_title)
        .to_string();

    let mut candidates = Vec::new();
    if let Some(pl) = child(root, "part-list") {
        for sp in pl
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "score-part")
        {
            let Some(id) = sp.attribute("id") else {
                continue;
            };
            candidates.push(PartCandidate {
                id: id.to_string(),
                name: child_text(sp, "part-name").unwrap_or("").to_string(),
                instruments: sp
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "score-instrument")
                    .filter_map(|i| child_text(i, "instrument-name").map(str::to_string))
                    .collect(),
            });
        }
    }
    let chosen = select_part(&candidates, part_id, file)?;
    let part_node = root
        .children()
        .find(|c| {
            c.is_element()
                && c.tag_name().name() == "part"
                && c.attribute("id") == Some(chosen.id.as_str())
        })
        .ok_or_else(|| {
            bad(
                file,
                format!("part {:?} is listed but has no content", chosen.id),
            )
        })?;

    let mut st = PartParser::new(file);
    for (index, m) in part_node
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "measure")
        .enumerate()
    {
        st.measure(index, m)?;
    }
    if st.measures.is_empty() {
        return Err(bad(file, format!("part {:?} has no measures", chosen.id)));
    }
    Ok(Parsed {
        title,
        omr: read_omr(root, file)?,
        software: read_software(root),
        review_status: read_review_status(root, file)?,
        part: PartInfo {
            id: chosen.id.clone(),
            name: chosen.name.clone(),
        },
        measures: st.measures,
        marks: st.marks,
        notes: st.notes,
        voices: st.voices,
        notation: st.notation,
    })
}

/// Reads one part, measure by measure, while carrying what later measures depend on.
struct PartParser<'f> {
    file: &'f str,
    divisions: Option<i64>,
    /// `None` = no time signature seen yet; `Some(None)` = senza misura.
    time: Option<Option<TimeSignature>>,
    transpose: Transpose,
    measures: Vec<Measure>,
    marks: Vec<MeasureMarks>,
    notes: Vec<ScoreNote>,
    voices: Vec<MeasureVoices>,
    /// Open ties: (voice, written pitch) -> index into `notes`.
    ties: HashMap<(String, String), usize>,
    notation: Vec<NotationMeasure>,
    cur: MeasureNotation,
}

impl<'f> PartParser<'f> {
    /// A parser at the start of the part.
    fn new(file: &'f str) -> Self {
        PartParser {
            file,
            divisions: None,
            time: None,
            transpose: Transpose::default(),
            measures: Vec::new(),
            marks: Vec::new(),
            notes: Vec::new(),
            voices: Vec::new(),
            ties: HashMap::new(),
            notation: Vec::new(),
            cur: MeasureNotation::default(),
        }
    }

    /// `divisions_value` in quarter notes; fails when no `<divisions>` has been seen.
    fn q(&self, divisions_value: i64, what: &str) -> Result<Q> {
        let d = self.divisions.ok_or_else(|| {
            bad(
                self.file,
                format!("a {what} appears before any <divisions>"),
            )
        })?;
        Ok(Ratio::new(divisions_value, d))
    }

    /// Read a measure's `<attributes>`: divisions, time signature and transposition, plus the
    /// clef, key and time signature for the notation. `pos` is where in the measure they apply.
    fn attributes(&mut self, a: Node<'_, '_>, pos: Q) -> Result<()> {
        let mut written = Attributes {
            clef: read_clef(a),
            key: child(a, "key")
                .and_then(|k| child_text(k, "fifths")?.parse().ok().map(|f| (k, f)))
                .map(|(k, fifths)| KeySignature {
                    fifths,
                    mode: child_text(k, "mode").map(str::to_string),
                }),
            time: None,
        };
        if let Some(d) = child_text(a, "divisions") {
            let v: i64 = d
                .parse()
                .map_err(|_| bad(self.file, format!("<divisions> {d:?} is not an integer")))?;
            if v <= 0 {
                return Err(bad(self.file, "<divisions> must be positive"));
            }
            self.divisions = Some(v);
        }
        if let Some(t) = child(a, "time") {
            if has_child(t, "senza-misura") {
                self.time = Some(None);
            } else if let (Some(b), Some(bt)) = (child_text(t, "beats"), child_text(t, "beat-type"))
            {
                let beats: u32 = b
                    .split('+')
                    .map(|p| p.trim().parse::<u32>())
                    .sum::<std::result::Result<u32, _>>()
                    .map_err(|_| bad(self.file, format!("<beats> {b:?} is not understood")))?;
                let beat_type: u32 = bt
                    .split('+')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .parse()
                    .map_err(|_| bad(self.file, format!("<beat-type> {bt:?} is not understood")))?;
                if beats == 0 || beat_type == 0 {
                    return Err(bad(self.file, "the time signature has a zero component"));
                }
                self.time = Some(Some(TimeSignature { beats, beat_type }));
                written.time = Some(TimeSignature { beats, beat_type });
            }
        }
        if let Some(t) = child(a, "transpose") {
            let num = |name: &str| {
                child_text(t, name)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0)
            };
            self.transpose = Transpose {
                diatonic: num("diatonic"),
                chromatic: num("chromatic"),
                octave_change: num("octave-change"),
            };
        }
        if written != Attributes::default() {
            if pos == Q::from_integer(0) {
                merge_attributes(&mut self.cur.attributes, written);
            } else {
                self.cur.mid_attributes.push(MidAttributes {
                    offset: Rational(pos),
                    attributes: written,
                });
            }
        }
        Ok(())
    }

    /// Read one `<measure>`, appending its notes, marks and voices.
    fn measure(&mut self, index: usize, m: Node<'_, '_>) -> Result<()> {
        let number = m
            .attribute("number")
            .map(str::to_string)
            .unwrap_or_else(|| (index + 1).to_string());
        let implicit = m.attribute("implicit") == Some("yes");
        let mut pos = Q::from_integer(0);
        let mut last_start = Q::from_integer(0);
        let mut voice_end: BTreeMap<String, Q> = BTreeMap::new();
        let mut counters: HashMap<String, usize> = HashMap::new();
        let mut barline_left: Option<Barline> = None;
        let mut barline_right: Option<Barline> = None;
        let mut jumps: Vec<JumpMark> = Vec::new();
        let mut marks = MeasureMarks::default();
        let first_note = self.notes.len();
        self.cur = MeasureNotation::default();

        for c in m.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "attributes" => {
                    self.attributes(c, pos)?;
                }
                "note" => {
                    let ts = match self.time {
                        Some(t) => t,
                        None => {
                            return Err(bad(
                                self.file,
                                format!(
                                    "measure {number} has notes but no time signature was given"
                                ),
                            ));
                        }
                    };
                    self.note(
                        index,
                        c,
                        ts,
                        &mut pos,
                        &mut last_start,
                        &mut voice_end,
                        &mut counters,
                        &number,
                    )?;
                }
                "backup" | "forward" => {
                    let d: i64 = child_text(c, "duration")
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(|| {
                            bad(
                                self.file,
                                format!(
                                    "measure {number}: <{}> without a valid <duration>",
                                    c.tag_name().name()
                                ),
                            )
                        })?;
                    let dq = self.q(d, "duration")?;
                    if c.tag_name().name() == "backup" {
                        pos -= dq;
                        if pos < Q::from_integer(0) {
                            return Err(bad(
                                self.file,
                                format!(
                                    "measure {number}: <backup> goes before the start of the measure"
                                ),
                            ));
                        }
                    } else {
                        pos += dq;
                        let voice = child_text(c, "voice").unwrap_or("1").to_string();
                        let e = voice_end.entry(voice).or_insert(Q::from_integer(0));
                        if pos > *e {
                            *e = pos;
                        }
                    }
                }
                "direction" => {
                    self.direction(c, pos, &mut marks, &mut jumps);
                }
                "sound" => {
                    self.sound(c, &mut jumps);
                }
                "barline" => {
                    let b = parse_barline(c);
                    if c.attribute("location") == Some("left") {
                        barline_left = Some(b);
                    } else {
                        barline_right = Some(b);
                    }
                }
                _ => {}
            }
        }

        // A time signature is required from the first measure on.
        let (ts_value, unmetered) = match self.time {
            None => {
                return Err(bad(
                    self.file,
                    format!("measure {number} comes before any time signature"),
                ));
            }
            Some(None) => (
                TimeSignature {
                    beats: 4,
                    beat_type: 4,
                },
                true,
            ),
            Some(Some(t)) => (t, false),
        };
        let actual = voice_end
            .values()
            .copied()
            .max()
            .unwrap_or_else(|| Q::from_integer(0));
        let expected = if unmetered {
            actual
        } else {
            ts_value.measure_length().0
        };

        // Notes that start at the same offset in the same measure are simultaneous (FR-011).
        let mut by_offset: BTreeMap<Q, Vec<usize>> = BTreeMap::new();
        for (i, n) in self.notes.iter().enumerate().skip(first_note) {
            if n.kind != NoteKind::Grace {
                by_offset.entry(n.offset.0).or_default().push(i);
            }
        }
        for group in by_offset.values().filter(|g| g.len() > 1) {
            for &i in group {
                self.notes[i].kind = NoteKind::Simultaneous;
            }
        }

        let cur = std::mem::take(&mut self.cur);
        let mut elements = cur.elements;
        let mut voice_rank: HashMap<String, usize> = HashMap::new();
        for e in &elements {
            let next = voice_rank.len();
            voice_rank.entry(e.voice.clone()).or_insert(next);
        }
        // The sort is stable, so equal keys stay in document order.
        elements.sort_by_key(|e| (e.offset, voice_rank[&e.voice]));
        self.notation.push(NotationMeasure {
            index,
            number: number.clone(),
            attributes: (index == 0 || cur.attributes != Attributes::default())
                .then_some(cur.attributes),
            mid_attributes: cur.mid_attributes,
            barline_left: barline_left.clone(),
            barline_right: barline_right.clone(),
            elements,
        });

        let sec = String::new();
        self.measures.push(Measure {
            index,
            number,
            time_signature: ts_value,
            expected_length: Rational(expected),
            actual_length: Rational(actual),
            implicit,
            barline_left,
            barline_right,
            jumps,
            section_id: sec,
        });
        self.marks.push(marks);
        self.voices.push(MeasureVoices {
            unmetered,
            voice_ends: voice_end.into_iter().collect(),
        });
        Ok(())
    }

    /// Read one `<note>`, advancing the position in the measure.
    #[allow(clippy::too_many_arguments)]
    fn note(
        &mut self,
        index: usize,
        n: Node<'_, '_>,
        ts: Option<TimeSignature>,
        pos: &mut Q,
        last_start: &mut Q,
        voice_end: &mut BTreeMap<String, Q>,
        counters: &mut HashMap<String, usize>,
        number: &str,
    ) -> Result<()> {
        if has_child(n, "cue") {
            return Ok(());
        }
        let is_chord = has_child(n, "chord");
        let is_grace = has_child(n, "grace");
        let is_rest = has_child(n, "rest");
        let voice = child_text(n, "voice")
            .filter(|v| !v.is_empty())
            .unwrap_or("1")
            .to_string();
        let dur = if is_grace {
            Q::from_integer(0)
        } else {
            let d: i64 = child_text(n, "duration")
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| {
                    bad(
                        self.file,
                        format!("measure {number}: a note has no valid <duration>"),
                    )
                })?;
            if d < 0 {
                return Err(bad(
                    self.file,
                    format!("measure {number}: a note has a negative <duration>"),
                ));
            }
            self.q(d, "note")?
        };
        let start = if is_chord { *last_start } else { *pos };
        if !is_chord && !is_grace {
            *last_start = *pos;
            *pos += dur;
        }
        if !is_grace {
            let end = start + dur;
            let e = voice_end.entry(voice.clone()).or_insert(Q::from_integer(0));
            if end > *e {
                *e = end;
            }
        }
        if is_rest {
            let whole = child(n, "rest").is_some_and(|r| r.attribute("measure") == Some("yes"));
            self.cur
                .elements
                .push(element_of(n, &voice, start, dur, ElementKind::Rest, whole));
            self.cur.last_chord = None;
            return Ok(());
        }
        let Some(p) = child(n, "pitch") else {
            // Unpitched or other non-pitched note: no score note, so no head either.
            if !is_chord {
                self.cur.last_chord = None;
            }
            return Ok(());
        };
        let step_text = child_text(p, "step").unwrap_or("");
        let step = Step::parse(step_text).ok_or_else(|| {
            bad(
                self.file,
                format!("measure {number}: unknown pitch step {step_text:?}"),
            )
        })?;
        let alter = child_text(p, "alter")
            .and_then(|a| a.parse::<f64>().ok())
            .map(|a| a.round() as i32)
            .unwrap_or(0);
        let octave: i32 = child_text(p, "octave")
            .and_then(|o| o.parse().ok())
            .ok_or_else(|| {
                bad(
                    self.file,
                    format!("measure {number}: a note has no valid <octave>"),
                )
            })?;

        let tie_stop = n.children().any(|c| {
            c.is_element() && c.tag_name().name() == "tie" && c.attribute("type") == Some("stop")
        });
        let tie_start = n.children().any(|c| {
            c.is_element() && c.tag_name().name() == "tie" && c.attribute("type") == Some("start")
        });
        let written_key = (voice.clone(), Pitch::spell(step, alter, octave));
        let mut head = NoteHead {
            written: WrittenPitch {
                step,
                alter,
                octave,
            },
            accidental: child_text(n, "accidental").map(Accidental::parse),
            tie_start,
            tie_stop,
            note_id: String::new(),
            continuation: false,
            string: None,
            fingering: None,
        };
        if tie_stop
            && !is_grace
            && let Some(&ni) = self.ties.get(&written_key)
        {
            let note = &mut self.notes[ni];
            note.duration = Rational(note.duration.0 + dur);
            head.note_id = note.id.clone();
            head.continuation = true;
            head.string = note.string;
            head.fingering = note.fingering;
            if !tie_start {
                self.ties.remove(&written_key);
            }
            self.add_head(n, &voice, start, dur, is_chord, head);
            return Ok(());
        }

        let mut string = None;
        let mut fingering = None;
        let mut ornament = false;
        let mut harmonic = false;
        for notations in n
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "notations")
        {
            for d in notations.descendants().filter(|d| d.is_element()) {
                match d.tag_name().name() {
                    "string" => {
                        if let Some(s) = d
                            .text()
                            .and_then(|t| t.trim().parse::<u8>().ok())
                            .filter(|s| (1..=4).contains(s))
                        {
                            string = Some(s);
                        }
                    }
                    "fingering" => {
                        if let Some(f) = d
                            .text()
                            .and_then(|t| t.trim().parse::<u8>().ok())
                            .filter(|f| *f <= 4)
                            && fingering != Some(Fingering::Thumb)
                        {
                            fingering = Some(Fingering::Finger(f));
                        }
                    }
                    "thumb-position" => fingering = Some(Fingering::Thumb),
                    "trill-mark" | "tremolo" => ornament = true,
                    "harmonic" => harmonic = true,
                    _ => {}
                }
            }
        }

        let pitch = apply_transpose(step, alter, octave, self.transpose);
        let counter = counters.entry(voice.clone()).or_insert(0);
        *counter += 1;
        let id = format!("m{}-v{}-n{}", index + 1, voice, counter);
        let ts_eff = ts.unwrap_or(TimeSignature {
            beats: 4,
            beat_type: 4,
        });
        let kind = if is_grace {
            NoteKind::Grace
        } else if is_chord {
            NoteKind::Simultaneous
        } else {
            NoteKind::Single
        };
        let ni = self.notes.len();
        head.note_id = id.clone();
        head.string = string;
        head.fingering = fingering;
        self.add_head(n, &voice, start, dur, is_chord, head);
        let position = markings::derive_position(string, fingering, pitch.midi);
        self.notes.push(ScoreNote {
            id,
            measure_index: index,
            voice,
            offset: Rational(start),
            duration: Rational(dur),
            pitch,
            kind,
            measure_excluded_reason: markings::excluded_reason(ornament, harmonic),
            string,
            fingering,
            position,
            subdivision: markings::subdivision(Rational(start), ts_eff),
            section_id: String::new(),
        });
        if tie_start && !is_grace {
            self.ties.insert(written_key, ni);
        }
        Ok(())
    }

    /// Put a notehead into the notation: into the open chord for a `<chord/>` note, else into a
    /// new element.
    fn add_head(
        &mut self,
        n: Node<'_, '_>,
        voice: &str,
        start: Q,
        dur: Q,
        is_chord: bool,
        head: NoteHead,
    ) {
        if is_chord && let Some(i) = self.cur.last_chord {
            self.cur.elements[i].heads.push(head);
            return;
        }
        let mut e = element_of(n, voice, start, dur, ElementKind::Chord, false);
        e.heads.push(head);
        self.cur.elements.push(e);
        self.cur.last_chord = Some(self.cur.elements.len() - 1);
    }

    /// Read the navigation attributes of a `<sound>`; true when any jump was found.
    fn sound(&self, s: Node<'_, '_>, jumps: &mut Vec<JumpMark>) -> bool {
        let mut any = false;
        let mut push = |kind, target: Option<&str>| {
            jumps.push(JumpMark {
                kind,
                target: target.map(str::to_string),
            });
            any = true;
        };
        if let Some(v) = s.attribute("segno") {
            push(NavigationKind::Segno, Some(v));
        }
        if let Some(v) = s.attribute("coda") {
            push(NavigationKind::Coda, Some(v));
        }
        if s.attribute("dacapo") == Some("yes") {
            push(NavigationKind::Dacapo, None);
        }
        if let Some(v) = s.attribute("dalsegno") {
            push(NavigationKind::Dalsegno, Some(v));
        }
        if s.attribute("fine").is_some_and(|f| f != "no") {
            push(NavigationKind::Fine, None);
        }
        if let Some(v) = s.attribute("tocoda") {
            push(NavigationKind::Tocoda, Some(v));
        }
        any
    }

    /// Read a `<direction>`: rehearsal marks, section titles and navigation.
    fn direction(
        &self,
        d: Node<'_, '_>,
        pos: Q,
        marks: &mut MeasureMarks,
        jumps: &mut Vec<JumpMark>,
    ) {
        let has_offset = child_text(d, "offset").is_some_and(|o| o != "0");
        let at_start = pos == Q::from_integer(0) && !has_offset;
        let sound = child(d, "sound");
        let sound_gave_jump = sound.map(|s| self.sound(s, jumps)).unwrap_or(false);
        for dt in d
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "direction-type")
        {
            for e in dt.children().filter(|c| c.is_element()) {
                match e.tag_name().name() {
                    "rehearsal" => {
                        let text = e.text().unwrap_or("").trim();
                        if !text.is_empty() && marks.rehearsal.is_none() {
                            marks.rehearsal = Some(text.to_string());
                        }
                    }
                    "words" => {
                        let text = e.text().unwrap_or("").trim().to_string();
                        let bold = e.attribute("font-weight") == Some("bold");
                        if bold && at_start && !is_known_term(&text) && marks.title.is_none() {
                            marks.title = Some(text.clone());
                        }
                        if !sound_gave_jump {
                            let lower = text.to_lowercase();
                            let kind = if lower.contains("d.c.") || lower.contains("da capo") {
                                Some(NavigationKind::Dacapo)
                            } else if lower.contains("d.s.") || lower.contains("dal segno") {
                                Some(NavigationKind::Dalsegno)
                            } else if lower == "fine" {
                                Some(NavigationKind::Fine)
                            } else if lower.starts_with("to coda") {
                                Some(NavigationKind::Tocoda)
                            } else {
                                None
                            };
                            if let Some(kind) = kind {
                                jumps.push(JumpMark { kind, target: None });
                            }
                        }
                    }
                    "segno" if !sound_gave_jump => jumps.push(JumpMark {
                        kind: NavigationKind::Segno,
                        target: None,
                    }),
                    "coda" if !sound_gave_jump => jumps.push(JumpMark {
                        kind: NavigationKind::Coda,
                        target: None,
                    }),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-part cello document around the given measures.
    fn doc(measures: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">
<score-partwise><part-list><score-part id="P1"><part-name>Cello</part-name></score-part></part-list>
<part id="P1">{measures}</part></score-partwise>"#
        )
    }

    const ATTR: &str = "<attributes><divisions>2</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>";

    /// A one-voice note element.
    fn n(step: &str, oct: i32, dur: i32) -> String {
        format!(
            "<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>{dur}</duration><voice>1</voice></note>"
        )
    }

    /// Parse a document built from `measures` and unwrap it.
    fn parse_ok(measures: &str) -> Parsed {
        parse(&doc(measures), "t", None, "t.xml").unwrap()
    }

    #[test]
    fn dtd_is_skipped_not_fetched_and_notes_are_read() {
        let p = parse_ok(&format!(
            "<measure number=\"1\">{ATTR}{}{}</measure>",
            n("C", 3, 4),
            n("D", 3, 4)
        ));
        assert_eq!(p.title, "t");
        assert_eq!(p.notes.len(), 2);
        assert_eq!(p.notes[0].pitch.name, "C3");
        assert_eq!(p.notes[1].offset, Rational::new(2, 1));
        assert_eq!(p.measures[0].actual_length, Rational::new(4, 1));
    }

    #[test]
    fn rejects_non_musicxml() {
        for (text, why) in [
            ("<html/>", "not MusicXML"),
            ("<score-timewise/>", "timewise"),
            ("plain text", "well-formed"),
        ] {
            let e = parse(text, "t", None, "f.xml").unwrap_err();
            assert_eq!(e.kind, ErrorKind::InvalidScore);
            assert!(e.message.contains(why), "{e}");
        }
    }

    #[test]
    fn divisions_changes_keep_time_exact() {
        let m1 = format!("<measure number=\"1\">{ATTR}{}</measure>", n("C", 3, 8));
        let m2 = format!(
            "<measure number=\"2\"><attributes><divisions>3</divisions></attributes>{}{}</measure>",
            n("D", 3, 3),
            n("E", 3, 9)
        );
        let p = parse_ok(&(m1 + &m2));
        assert_eq!(p.notes[2].offset, Rational::new(1, 1));
        assert_eq!(p.notes[2].duration, Rational::new(3, 1));
        assert_eq!(p.measures[1].actual_length, Rational::new(4, 1));
    }

    #[test]
    fn backup_and_forward_move_the_cursor() {
        let m = format!(
            "<measure number=\"1\">{ATTR}{}<backup><duration>8</duration></backup><note><pitch><step>E</step><octave>2</octave></pitch><duration>4</duration><voice>2</voice></note><forward><duration>4</duration><voice>2</voice></forward></measure>",
            n("C", 3, 8)
        );
        let p = parse_ok(&m);
        assert_eq!(p.notes.len(), 2);
        assert_eq!(
            p.notes[0].kind,
            NoteKind::Simultaneous,
            "same onset in two voices"
        );
        assert_eq!(p.notes[1].kind, NoteKind::Simultaneous);
        assert_eq!(p.measures[0].actual_length, Rational::new(4, 1));
        let ends: Vec<_> = p.voices[0]
            .voice_ends
            .iter()
            .map(|(v, e)| (v.clone(), *e))
            .collect();
        assert_eq!(
            ends,
            [
                ("1".to_string(), Ratio::new(4, 1)),
                ("2".to_string(), Ratio::new(4, 1))
            ]
        );
    }

    #[test]
    fn tie_across_the_barline_merges_into_the_first_note() {
        let tie = |t: &str| format!("<tie type=\"{t}\"/>");
        let m1 = format!(
            "<measure number=\"1\">{ATTR}{}<note><pitch><step>G</step><octave>2</octave></pitch><duration>4</duration><voice>1</voice>{}</note></measure>",
            n("C", 3, 4),
            tie("start")
        );
        let m2 = format!(
            "<measure number=\"2\"><note><pitch><step>G</step><octave>2</octave></pitch><duration>2</duration><voice>1</voice>{}</note>{}</measure>",
            tie("stop"),
            n("A", 2, 6)
        );
        let p = parse_ok(&(m1 + &m2));
        assert_eq!(p.notes.len(), 3);
        assert_eq!(p.notes[1].duration, Rational::new(3, 1));
        assert_eq!(p.notes[1].measure_index, 0);
    }

    #[test]
    fn transposition_respects_spelling() {
        let t = Transpose {
            diatonic: -1,
            chromatic: -2,
            octave_change: 0,
        }; // B-flat instrument sounding a tone lower
        let p = apply_transpose(Step::D, 0, 4, t);
        assert_eq!((p.step, p.alter, p.octave, p.midi), (Step::C, 0, 4, 60));
        let p = apply_transpose(Step::E, 0, 4, t);
        assert_eq!((p.step, p.alter), (Step::D, 0));
        let p = apply_transpose(
            Step::C,
            0,
            4,
            Transpose {
                diatonic: 0,
                chromatic: 0,
                octave_change: -1,
            },
        );
        assert_eq!((p.name.as_str(), p.midi), ("C3", 48));
        let p = apply_transpose(
            Step::B,
            0,
            3,
            Transpose {
                diatonic: 1,
                chromatic: 2,
                octave_change: 0,
            },
        );
        assert_eq!(p.name, "C#4");
    }

    #[test]
    fn senza_misura_measures_are_unmetered() {
        let m = format!(
            "<measure number=\"1\"><attributes><divisions>2</divisions><time><senza-misura/></time></attributes>{}</measure>",
            n("C", 3, 14)
        );
        let p = parse_ok(&m);
        assert!(p.voices[0].unmetered);
        assert_eq!(p.measures[0].expected_length, p.measures[0].actual_length);
    }

    #[test]
    fn missing_time_signature_is_an_error() {
        let m = format!(
            "<measure number=\"1\"><attributes><divisions>2</divisions></attributes>{}</measure>",
            n("C", 3, 2)
        );
        let e = parse(&doc(&m), "t", None, "f.xml").unwrap_err();
        assert!(e.message.contains("time signature"), "{e}");
    }

    #[test]
    fn barlines_endings_and_jumps_are_read() {
        let m = format!(
            "<measure number=\"1\">{ATTR}<barline location=\"left\"><bar-style>heavy-light</bar-style><repeat direction=\"forward\"/></barline>{}<direction><direction-type><words>To Coda</words></direction-type></direction><barline location=\"right\"><ending number=\"1, 2\" type=\"stop\"/><repeat direction=\"backward\" times=\"3\"/></barline></measure>",
            n("C", 3, 8)
        );
        let p = parse_ok(&m);
        let ms = &p.measures[0];
        assert_eq!(
            ms.barline_left.as_ref().unwrap().repeat.unwrap().direction,
            RepeatDirection::Forward
        );
        let right = ms.barline_right.as_ref().unwrap();
        assert_eq!(right.repeat.unwrap().times, Some(3));
        assert_eq!(right.ending.as_ref().unwrap().numbers, vec![1, 2]);
        assert_eq!(
            ms.jumps,
            vec![JumpMark {
                kind: NavigationKind::Tocoda,
                target: None
            }]
        );
    }

    #[test]
    fn cello_is_chosen_by_name_or_part_id() {
        let two = |a: &str, b: &str| {
            format!(
                r#"<score-partwise><part-list><score-part id="P1"><part-name>{a}</part-name></score-part><score-part id="P2"><part-name>{b}</part-name></score-part></part-list>
<part id="P1"><measure number="1">{ATTR}{}</measure></part><part id="P2"><measure number="1">{ATTR}{}</measure></part></score-partwise>"#,
                n("C", 4, 8),
                n("C", 2, 8)
            )
        };
        assert_eq!(
            parse(&two("Piano", "Violoncello"), "t", None, "f")
                .unwrap()
                .part
                .id,
            "P2"
        );
        assert_eq!(
            parse(&two("Vc.", "Violin"), "t", None, "f")
                .unwrap()
                .part
                .id,
            "P1"
        );
        assert_eq!(
            parse(&two("Cello 1", "Cello 2"), "t", None, "f")
                .unwrap_err()
                .kind,
            ErrorKind::AmbiguousPart
        );
        assert_eq!(
            parse(&two("A", "B"), "t", Some("P2"), "f").unwrap().part.id,
            "P2"
        );
        assert_eq!(
            parse(&two("A", "B"), "t", Some("P7"), "f")
                .unwrap_err()
                .kind,
            ErrorKind::InvalidArgument
        );
    }

    #[test]
    fn known_terms_are_not_section_titles() {
        for w in [
            "Allegro",
            "allegro moderato",
            "dolce",
            "Fine",
            "D.C. al Fine",
            "pizz.",
        ] {
            assert!(is_known_term(w), "{w}");
        }
        for w in ["Variation I", "Cadenza", "Minuet"] {
            assert!(!is_known_term(w), "{w}");
        }
    }
}
