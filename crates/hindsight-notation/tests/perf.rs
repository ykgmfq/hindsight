//! Time budgets for layout and mark drawing. Run in release: `cargo test -p hindsight-notation
//! --release -- --ignored perf`.
mod support;

use hindsight_core::{DeclaredProvenance, ImportScore, Include};
use hindsight_notation::{draw_marks, layout};
use std::time::{Duration, Instant};
use support::*;

const MEASURES: usize = 375;
const NOTES_PER_MEASURE: usize = 8;
const RUNS: usize = 20;

/// The MusicXML of one note.
fn note(
    step: &str,
    alter: i32,
    octave: i32,
    divisions: u32,
    ty: &str,
    extra: &str,
    tech: &str,
) -> String {
    let alter = if alter != 0 {
        format!("<alter>{alter}</alter>")
    } else {
        String::new()
    };
    format!(
        "<note>{extra}<pitch><step>{step}</step>{alter}<octave>{octave}</octave></pitch>\
         <duration>{divisions}</duration><voice>1</voice><type>{ty}</type>{tech}</note>"
    )
}

/// 4/4: four beamed eighths with accidentals and fingerings, a double stop on beat 3, two
/// eighths with a string mark. Eight notes.
fn dense_measure(number: usize) -> String {
    let tech = |f: u8, s: u8| {
        format!(
            "<notations><technical><fingering>{f}</fingering><string>{s}</string></technical></notations>"
        )
    };
    let beam = |kind: &str| format!("<beam number=\"1\">{kind}</beam>");
    let mut m = format!("<measure number=\"{number}\">");
    if number == 1 {
        m.push_str("<attributes><divisions>12</divisions><key><fifths>-2</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>F</sign><line>4</line></clef></attributes>");
    }
    let eighths = [
        ("C", 1, 3, "begin", 1),
        ("D", 0, 3, "continue", 2),
        ("E", 0, 3, "continue", 3),
        ("F", 1, 3, "end", 4),
    ];
    for (step, alter, octave, b, f) in eighths {
        let acc = if alter != 0 {
            "<accidental>sharp</accidental>"
        } else {
            ""
        };
        m.push_str(&note(
            step,
            alter,
            octave,
            6,
            "eighth",
            "",
            &format!("{acc}{}{}", beam(b), tech(f, 2)),
        ));
    }
    m.push_str(&note("G", 0, 2, 12, "quarter", "", &tech(1, 3)));
    m.push_str(&note("D", 0, 3, 12, "quarter", "<chord/>", ""));
    m.push_str(&note(
        "A",
        0,
        2,
        6,
        "eighth",
        "",
        &format!("{}{}", beam("begin"), tech(0, 3)),
    ));
    m.push_str(&note(
        "B",
        -1,
        2,
        6,
        "eighth",
        "",
        &format!("<accidental>flat</accidental>{}{}", beam("end"), tech(2, 3)),
    ));
    m.push_str("</measure>");
    m
}

/// A one-part score of `MEASURES` dense measures.
fn dense_score() -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><score-partwise version=\"4.0\"><work><work-title>Perf</work-title></work>\
         <part-list><score-part id=\"P1\"><part-name>Cello</part-name></score-part></part-list><part id=\"P1\">",
    );
    for n in 1..=MEASURES {
        s.push_str(&dense_measure(n));
    }
    s.push_str("</part></score-partwise>");
    s
}

/// The middle value of the durations.
fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

/// Layout and mark drawing on a large score built by repeating a dense measure.
#[test]
#[ignore = "perf: run in release"]
fn perf_layout_under_50_ms_and_3000_marks_under_5_ms() {
    let dir = std::env::temp_dir().join(format!("hindsight-notation-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dense.musicxml");
    std::fs::write(&path, dense_score()).unwrap();

    let engine = test_engine();
    let mut req = ImportScore::new(path);
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    let summary = engine.import_score(req).expect("import");
    let notation = engine.notation(&summary.id).expect("notation");
    let score = engine.score(&summary.id, Include::ALL).expect("score");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(summary.note_count, MEASURES * NOTES_PER_MEASURE);
    assert_eq!(summary.note_count, 3000);

    let req = request(1000.0, true);
    let mut layout_times = Vec::new();
    let mut last = None;
    for _ in 0..RUNS {
        let t = Instant::now();
        let l = layout(&notation, &req);
        layout_times.push(t.elapsed());
        last = Some(l);
    }
    let l = last.unwrap();
    assert_eq!(l.notes().count(), 3000);
    let med = median(layout_times);
    println!("layout of 3000 notes: median {med:?}");
    assert!(med < Duration::from_millis(50), "layout median {med:?}");

    let ids: Vec<String> = score.notes.unwrap().iter().map(|n| n.id.clone()).collect();
    let marks = marks_one_per_note(&ids);
    assert_eq!(marks.len(), 3000);
    let mut mark_times = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        let layer = draw_marks(&l, &marks);
        mark_times.push(t.elapsed());
        assert_eq!(layer.skipped, 0);
    }
    let med = median(mark_times);
    println!("draw_marks with 3000 marks: median {med:?}");
    assert!(med < Duration::from_millis(5), "draw_marks median {med:?}");
}
