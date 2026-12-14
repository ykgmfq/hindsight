//! Self-test of the test support: the seeded synthesiser, the performance planner and
//! its ground truth, and the analysis score fixtures. It proves the test tools are right before the
//! analysis tests rely on them. It does not touch the analysis code.
mod support;

use hindsight_audio::{AudioSource, MemorySource};
use hindsight_core::*;
use std::collections::BTreeMap;
use support::performance::{self, Anchor, DoubleStops, PerformanceSpec, Truth, presets, reference};
use support::synth::{self, Adsr, SynthConfig, TempoCurve, Tone, Vibrato};
use support::*;

/// Samples per second of the synthesiser's default configuration.
const SR: f64 = synth::DEFAULT_SAMPLE_RATE as f64;

// ----- helpers -----------------------------------------------------------------------------------

/// Normalised autocorrelation estimate of the fundamental near `expected_hz`, in cents from A4.
fn measure_cents(x: &[f32], sr: u32, expected_hz: f64) -> f64 {
    let sr = f64::from(sr);
    let lo = (sr / (expected_hz * 1.03)).floor() as usize;
    let hi = (sr / (expected_hz / 1.03)).ceil() as usize;
    let n = x.len() - hi - 1;
    let r = |lag: usize| -> f64 {
        let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..n {
            let (a, b) = (f64::from(x[i]), f64::from(x[i + lag]));
            xy += a * b;
            xx += a * a;
            yy += b * b;
        }
        xy / (xx * yy).sqrt().max(1e-12)
    };
    let (mut best, mut best_r) = (lo, f64::MIN);
    for lag in lo..=hi {
        let v = r(lag);
        if v > best_r {
            best_r = v;
            best = lag;
        }
    }
    let (a, b, c) = (r(best - 1), r(best), r(best + 1));
    let shift = 0.5 * (a - c) / (a - 2.0 * b + c);
    synth::hz_to_cents(sr / (best as f64 + shift))
}

/// The root mean square of `x`.
fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// An engine with the named score imported.
fn import(name: &str) -> (Engine, Score) {
    let engine = test_engine();
    let score = import_full(&engine, name);
    (engine, score)
}

/// The unfolded events of a score.
fn events_of(score: &Score) -> &[UnfoldedEvent] {
    &score.unfolded.as_ref().unwrap().events
}

/// The first event of a 1-based bar.
fn first_event_of_bar(score: &Score, bar_1based: usize) -> usize {
    events_of(score)
        .iter()
        .find(|e| e.occurrence >= bar_1based - 1)
        .unwrap()
        .index
}

// ----- the synthesiser ---------------------------------------------------------------------------

#[test]
fn synth_is_deterministic_for_a_seed_and_noise_depends_on_it() {
    let tones = [
        Tone::new(0.1, 0.5, -1700.0).with_vibrato(Some(Vibrato::default())),
        Tone::new(0.7, 0.4, -1500.0),
    ];
    let cfg = SynthConfig {
        noise_rms: 0.01,
        ..SynthConfig::seeded(7)
    };
    let a = cfg.render(&tones, 1.3);
    let b = cfg.render(&tones, 1.3);
    assert_eq!(a, b, "same seed, same samples");
    let c = SynthConfig {
        seed: 8,
        ..cfg.clone()
    }
    .render(&tones, 1.3);
    assert_ne!(a, c, "another seed gives other noise");
    // Without noise the seed does not matter and silence is exactly zero.
    let q1 = SynthConfig::seeded(1).render(&tones, 1.3);
    let q2 = SynthConfig::seeded(2).render(&tones, 1.3);
    assert_eq!(q1, q2);
    assert!(
        SynthConfig::seeded(1)
            .render(&[], 1.0)
            .iter()
            .all(|s| *s == 0.0)
    );
    assert_eq!(a.len(), (1.3 * SR).round() as usize);
}

#[test]
fn synth_samples_round_trip_through_a_memory_source() {
    let cfg = SynthConfig::seeded(3);
    let samples = cfg.render(&[Tone::new(0.0, 0.3, 0.0)], 0.4);
    assert_eq!(cfg.sample_rate, hindsight_audio::SAMPLE_RATE);
    let source = MemorySource::from_samples(samples.clone());
    let mut stream = source.open().unwrap();
    let mut back = Vec::new();
    while let Some(chunk) = stream.read().unwrap() {
        back.extend_from_slice(chunk);
    }
    assert_eq!(back, samples);
}

#[test]
fn tone_frequency_matches_the_requested_cents() {
    // From low C2 (-3300 cents from A4) to A4, including fractions and a semitone-plus offset.
    for &cents in &[-3300.0, -2600.0, -1234.5, -35.0, 0.0, 14.5, 140.0] {
        for harmonics in [vec![1.0], SynthConfig::default().harmonics] {
            let cfg = SynthConfig {
                harmonics,
                ..SynthConfig::seeded(1)
            };
            let samples = cfg.render(&[Tone::new(0.0, 1.0, cents)], 1.0);
            // The same 0.37 s stretch as at 44.1 kHz, after the attack and before the release.
            let window = &samples[4_000..4_000 + 8_192];
            let got = measure_cents(window, cfg.sample_rate, synth::cents_to_hz(cents));
            assert!(
                (got - cents).abs() < 0.5,
                "asked {cents} cents, measured {got}"
            );
        }
    }
}

#[test]
fn vibrato_is_centred_on_the_requested_pitch() {
    // 8 full vibrato cycles at 5 Hz after the fade-in.
    let vib = Vibrato {
        rate_hz: 5.0,
        depth_cents: 20.0,
        delay_s: 0.2,
    };
    let cents = -1900.0;
    let cfg = SynthConfig::seeded(1);
    let samples = cfg.render(&[Tone::new(0.0, 2.4, cents).with_vibrato(Some(vib))], 2.4);
    let start = (0.4 * SR) as usize;
    let len = (1.6 * SR) as usize; // 8 cycles
    let got = measure_cents(
        &samples[start..start + len],
        cfg.sample_rate,
        synth::cents_to_hz(cents),
    );
    assert!((got - cents).abs() < 2.5, "vibrato centre {got} vs {cents}");
}

#[test]
fn envelope_has_attack_sustain_release_and_silence_outside() {
    let a = Adsr::default();
    assert_eq!(a.level(-0.1, 1.0), 0.0);
    assert!(a.level(0.001, 1.0) < 0.05);
    assert!((a.level(0.025 + 0.06, 1.0) - 0.85).abs() < 1e-9);
    assert!((a.level(0.5, 1.0) - 0.85).abs() < 1e-9);
    assert!(a.level(0.99, 1.0) < 0.2);
    assert_eq!(a.level(1.0, 1.0), 0.0);
    // A tone shorter than its envelope is scaled, never silent.
    assert!(a.level(0.03, 0.06) > 0.3);

    let cfg = SynthConfig::seeded(1);
    let s = cfg.render(&[Tone::new(0.5, 0.5, 0.0)], 1.5);
    assert_eq!(rms(&s[..(0.49 * SR) as usize]), 0.0);
    assert!(rms(&s[(0.6 * SR) as usize..(0.9 * SR) as usize]) > 0.1);
    assert_eq!(rms(&s[(1.01 * SR) as usize..]), 0.0);
}

#[test]
fn tempo_curve_integrates_constant_and_drifting_tempo() {
    let c = TempoCurve::constant(120.0, 16.0);
    assert!((c.seconds_at(8.0) - 4.0).abs() < 1e-9);
    assert!((c.seconds_between(2.0, 3.5) - 0.75).abs() < 1e-9);

    // +10 % ramp over beats 4..12 that is held: qpm 100 -> 110.
    let d = TempoCurve::new(
        100.0,
        vec![synth::Ramp {
            from_beat: 4.0,
            to_beat: 12.0,
            percent: 10.0,
            hold: true,
        }],
        20.0,
    );
    assert!((d.qpm_at(4.0) - 100.0).abs() < 1e-9);
    assert!((d.qpm_at(12.0) - 110.0).abs() < 1e-9);
    assert!((d.qpm_at(16.0) - 110.0).abs() < 1e-9);
    // Closed form: 60/q(b) with q = 100 (1 + 0.1 (b-4)/8): integral = 60/(100 * 0.0125) * ln(1.1).
    let ramp = 60.0 / (100.0 * 0.1 / 8.0) * 1.1f64.ln();
    let expect = 4.0 * 0.6 + ramp + 4.0 * 60.0 / 110.0;
    assert!(
        (d.seconds_at(16.0) - expect).abs() < 1e-3,
        "{} vs {expect}",
        d.seconds_at(16.0)
    );
    // Not held: back to base.
    let n = TempoCurve::new(
        100.0,
        vec![synth::Ramp {
            from_beat: 4.0,
            to_beat: 12.0,
            percent: 10.0,
            hold: false,
        }],
        20.0,
    );
    assert!((n.qpm_at(13.0) - 100.0).abs() < 1e-9);
}

// ----- the reference -----------------------------------------------------------------------------

#[test]
fn reference_matches_the_r10_examples() {
    let off = |s, a| reference::offset_from_et(s, a);
    assert!((off('C', 1) - 7.8).abs() < 0.05, "C#");
    assert!((off('D', -1) + 15.6).abs() < 0.05, "Db");
    assert!((off('F', 0) + 7.8).abs() < 0.05, "F");
    assert!((off('E', 0) - 2.0).abs() < 0.05, "E");
    // Open strings C2, G2, D3, A3 (ADR 0006: -5.9, -3.9, -2.0, 0).
    assert!((off('C', 0) + 5.9).abs() < 0.05);
    assert!((off('G', 0) + 3.9).abs() < 0.05);
    assert!((off('D', 0) + 2.0).abs() < 0.05);
    assert!(off('A', 0).abs() < 1e-9);
    // Absolute: A3 is exactly -1200, C#4 (MIDI 61) is -800 + 7.82.
    assert!((reference::cents('A', 0, 57) + 1200.0).abs() < 1e-9);
    assert!((reference::cents('C', 1, 61) + 800.0 - 7.82).abs() < 0.01);
}

// ----- the planner -------------------------------------------------------------------------------

#[test]
fn perfect_take_has_one_note_per_event_at_the_scheduled_times() {
    let (_e, score) = import("scale_g_major.musicxml");
    let perf = presets::perfect(1).perform(&score);
    let events = events_of(&score);
    let t = &perf.truth;
    assert_eq!(t.notes.len(), events.len());
    assert!(t.jumps.is_empty() && t.missed_event_indices.is_empty());
    assert_eq!(t.score_title, "G Major Scale");
    assert_eq!(t.reference, "melodic-pythagorean-a");
    for (n, e) in t.notes.iter().zip(events) {
        assert_eq!(n.event_index, Some(e.index));
        // 96 qpm: 0.625 s per quarter; 0.6 s lead-in.
        let want = 0.6 + e.beat.to_f64() * 60.0 / 96.0;
        assert!((n.onset_s - want).abs() < 1e-3, "{} vs {want}", n.onset_s);
        assert!(n.measured && n.excluded.is_none());
        assert_eq!(n.true_deviation_cents, Some(0.0));
        assert_eq!(n.true_cents, n.reference_cents);
    }
    // The first note is G2 = MIDI 43: -2600 + 1.955 * (1 - 3).
    assert_eq!(t.notes[0].pitch, "G2");
    assert!((t.notes[0].true_cents - (-2600.0 - 3.91)).abs() < 1e-9);
    assert!(perf.duration_s() > t.notes.last().unwrap().onset_s);
}

#[test]
fn planner_is_deterministic_and_the_seed_changes_the_randomness() {
    let (_e, score) = import("scale_g_major.musicxml");
    let a = presets::clean(5).perform(&score);
    let b = presets::clean(5).perform(&score);
    assert_eq!(a.samples, b.samples);
    assert_eq!(a.truth, b.truth);
    let c = presets::clean(6).perform(&score);
    assert_ne!(a.truth.notes[3].onset_s, c.truth.notes[3].onset_s);
    // Jitter and deviations stay inside their clips.
    for n in &a.truth.notes {
        assert!((n.onset_s - n.scheduled_onset_s).abs() <= 0.015 + 1e-9);
        assert!(n.true_deviation_cents.unwrap().abs() <= 4.0 + 1e-9);
    }
    // Changing only the offset does not reshuffle the random draws.
    let d = presets::clean(5).with_offset(-35.0).perform(&score);
    for (x, y) in a.truth.notes.iter().zip(&d.truth.notes) {
        assert_eq!(x.onset_s, y.onset_s);
        assert_eq!(x.true_deviation_cents, y.true_deviation_cents);
        assert!((y.true_cents - x.true_cents + 35.0).abs() < 1e-9);
    }
}

#[test]
fn truth_for_a_restart_is_consistent_with_the_unfolded_score() {
    let (_e, score) = import("scale_g_major.musicxml");
    let events = events_of(&score);
    let spec = presets::restart_at_bar(1, 9, 2);
    let perf = spec.perform(&score);
    let t = &perf.truth;
    let bar9 = first_event_of_bar(&score, 9);
    // Played: events 0..bar9+2, then bar9..end.
    let want: Vec<usize> = (0..bar9 + 2).chain(bar9..events.len()).collect();
    let got: Vec<usize> = t.notes.iter().map(|n| n.event_index.unwrap()).collect();
    assert_eq!(got, want);
    assert!(t.missed_event_indices.is_empty());
    assert_eq!(t.jumps.len(), 1);
    let j = &t.jumps[0];
    assert_eq!(j.kind, JumpKind::Restart);
    assert_eq!((j.from_event, j.to_event), (bar9 + 1, bar9));
    assert_eq!(j.played_index, bar9 + 2);
    assert_eq!(t.notes[j.played_index].event_index, Some(bar9));
    assert_eq!(j.at_s, t.notes[j.played_index].onset_s);
    // The restart pause shows as a gap before the restarted note, none elsewhere.
    let gap = t.notes[j.played_index].onset_s - t.notes[j.played_index - 1].onset_s;
    assert!(gap > 1.2, "restart gap {gap}");
    // Bar 9 has the same score notes the second time and the runs are numbered.
    assert_eq!(t.notes[bar9].note_id, t.notes[j.played_index].note_id);
    assert_eq!(t.notes[0].run_index, 0);
    assert_eq!(t.notes.last().unwrap().run_index, 1);
    assert_eq!(t.distinct_events_played(), events.len());
}

#[test]
fn truth_for_a_skip_is_consistent_with_the_unfolded_score() {
    let (_e, score) = import("scale_g_major.musicxml");
    let events = events_of(&score);
    let perf = presets::skip_bars(1, 13, 16).perform(&score);
    let t = &perf.truth;
    let b13 = first_event_of_bar(&score, 13);
    let missed: Vec<usize> = (b13..events.len()).collect();
    assert_eq!(
        t.missed_event_indices, missed,
        "bars 13 to 16 are the end of the piece"
    );
    assert_eq!(t.notes.len(), b13);

    // A skip in the middle: bars 5-6 skipped.
    let perf = presets::skip_bars(1, 5, 6).perform(&score);
    let t = &perf.truth;
    let (b5, b7) = (first_event_of_bar(&score, 5), first_event_of_bar(&score, 7));
    assert_eq!(t.missed_event_indices, (b5..b7).collect::<Vec<_>>());
    assert_eq!(t.jumps.len(), 1);
    let j = &t.jumps[0];
    assert_eq!(j.kind, JumpKind::SkipForward);
    assert_eq!((j.from_event, j.to_event), (b5 - 1, b7));
    assert_eq!(t.notes[j.played_index].event_index, Some(b7));
    // No pause at a skip: the next note follows on the beat grid of the original tempo.
    let sched_gap =
        t.notes[j.played_index].scheduled_onset_s - t.notes[j.played_index - 1].scheduled_onset_s;
    assert!((sched_gap - 0.625).abs() < 1e-6, "skip gap {sched_gap}");
    // Every jump target is the first event of a bar (a legal alignment target).
    let ev = &events[j.to_event];
    assert!(ev.is_measure_start);
}

#[test]
fn restart_then_skip_compose_and_repeat_until_makes_a_long_take() {
    let (_e, score) = import("scale_g_major.musicxml");
    let spec = PerformanceSpec::default().with_runs(vec![
        performance::Run::new(Anchor::Start, Anchor::InMeasure(4, 1)),
        performance::Run::new(Anchor::Measure(2), Anchor::Measure(8)),
        performance::Run::new(Anchor::Measure(12), Anchor::End),
    ]);
    let t = spec.perform(&score).truth;
    let kinds: Vec<JumpKind> = t.jumps.iter().map(|j| j.kind).collect();
    assert_eq!(kinds, vec![JumpKind::Restart, JumpKind::SkipForward]);

    let long = presets::long_take(2, 100.0).perform(&score);
    assert!(long.duration_s() >= 100.0);
    assert!(long.truth.jumps.len() >= 2);
    assert!(long.truth.jumps.iter().all(|j| j.kind == JumpKind::Restart));
    assert!(long.truth.missed_event_indices.is_empty());
}

#[test]
fn wrong_notes_double_stops_and_drift_are_in_the_truth() {
    let (_e, score) = import("double_stops.musicxml");
    let events = events_of(&score);
    assert_eq!(events.len(), 40, "30 single notes and 10 double stops");

    let perf = presets::double_stops(1).perform(&score);
    let t = &perf.truth;
    assert_eq!(t.notes.len(), 50);
    assert_eq!(t.simultaneous_notes().count(), 20);
    assert_eq!(t.measured_notes().count(), 30);
    assert!(t.missed_event_indices.is_empty());

    let low = presets::double_stops(1)
        .with_double_stops(DoubleStops::Lowest)
        .perform(&score)
        .truth;
    assert_eq!(low.notes.len(), 40);
    let skip = presets::double_stops(1)
        .with_double_stops(DoubleStops::Skip)
        .perform(&score)
        .truth;
    assert_eq!(skip.notes.len(), 30);
    assert_eq!(skip.missed_event_indices.len(), 10);

    // Wrong notes: exactly these events, 5 of them, are marked and have no true deviation.
    let singles: Vec<usize> = events
        .iter()
        .filter(|e| e.note_ids.len() == 1)
        .map(|e| e.index)
        .collect();
    let wrong_events: Vec<usize> = (0..5).map(|k| singles[3 + 6 * k]).collect();
    let w = presets::wrong_notes(1, &wrong_events).perform(&score).truth;
    let marked: Vec<usize> = w.wrong_notes().map(|n| n.event_index.unwrap()).collect();
    assert_eq!(marked, wrong_events);
    for n in w.wrong_notes() {
        assert!(n.true_deviation_cents.is_none() && !n.measured);
        let semis = (n.true_cents - n.reference_cents) / 100.0;
        assert!((semis - semis.round()).abs() < 1e-9 && semis.round() != 0.0);
    }
    // Known per-note deviations by pitch name and by event.
    let spec = presets::perfect(1)
        .with_pitch_deviation("F#3", -18.0)
        .with_event_deviation(0, 11.0);
    let t = spec.perform(&score).truth;
    assert_eq!(t.notes[0].true_deviation_cents, Some(11.0));
    for n in t
        .notes
        .iter()
        .filter(|n| n.pitch == "F#3" && n.event_index != Some(0))
    {
        assert_eq!(n.true_deviation_cents, Some(-18.0));
        assert!((n.true_cents - n.reference_cents + 18.0).abs() < 1e-9);
    }
}

#[test]
fn tempo_drift_changes_the_scheduled_onsets_as_specified() {
    let (_e, score) = import("scale_g_major.musicxml");
    let steady = presets::perfect(1).perform(&score).truth;
    let drift = presets::perfect(1)
        .with_drift(Anchor::Measure(4), Anchor::Measure(12), 10.0, true)
        .perform(&score)
        .truth;
    // Before the ramp nothing moves; at the end of the ramp the take is ahead; the tempo after it
    // is +10 %.
    let b4 = first_event_of_bar(&score, 5);
    assert_eq!(steady.notes[b4 - 1].onset_s, drift.notes[b4 - 1].onset_s);
    let last = steady.notes.len() - 1;
    assert!(drift.notes[last].onset_s < steady.notes[last].onset_s - 1.0);
    let b13 = first_event_of_bar(&score, 13);
    let step = drift.notes[b13 + 1].scheduled_onset_s - drift.notes[b13].scheduled_onset_s;
    assert!((step - 0.625 / 1.1).abs() < 1e-6, "held tempo step {step}");
}

#[test]
fn planned_audio_has_the_truth_pitch_and_onset() {
    let (_e, score) = import("scale_g_major.musicxml");
    let spec = presets::clean(11)
        .with_pitch_deviation("C3", 14.0)
        .with_offset(-35.0)
        .with_vibrato(None);
    let perf = spec.perform(&score);
    let sr = perf.sample_rate;
    let mut checked = 0;
    for n in perf.truth.notes.iter().take(32) {
        let start = ((n.onset_s + 0.15) * f64::from(sr)) as usize;
        let len = 8_192;
        assert!(n.duration_s > 0.15 + len as f64 / f64::from(sr) - 0.05);
        let got = measure_cents(
            &perf.samples[start..start + len],
            sr,
            synth::cents_to_hz(n.true_cents),
        );
        assert!(
            (got - n.true_cents).abs() < 1.5,
            "{} at {:.2}s: truth {:.2} measured {got:.2}",
            n.pitch,
            n.onset_s,
            n.true_cents
        );
        // The attack starts at the truth onset: silent before the gap, loud after.
        let on = (n.onset_s * f64::from(sr)) as usize;
        if checked == 0 {
            assert!(
                rms(&perf.samples[on - 400..on - 100]) < 0.005,
                "noise floor before the first note"
            );
        }
        assert!(rms(&perf.samples[on + 3000..on + 6000]) > 0.05);
        checked += 1;
    }
    assert_eq!(checked, 32);
}

#[test]
fn silence_short_takes_and_files() {
    let s = presets::silence(3.0);
    assert!(s.truth.silent && s.truth.notes.is_empty());
    assert!(s.samples.iter().all(|v| *v == 0.0));
    assert!((s.duration_s() - 3.0).abs() < 1e-3);

    let (_e, score) = import("scale_g_major.musicxml");
    let short = presets::too_short(1).perform(&score);
    assert!((short.duration_s() - 0.4).abs() < 1e-3);
    assert!(short.truth.notes.iter().all(|n| n.onset_s < 0.4));
    assert!(!short.truth.notes.is_empty());

    let perf = presets::clean(1).perform(&score);
    let dir = tempfile::tempdir().unwrap();
    let truth_path = dir.path().join("take.truth.json");
    perf.truth.write_json(&truth_path);
    let json = std::fs::read_to_string(&truth_path).unwrap();
    let back = Truth::from_json(&json);
    // serde_json without `float_roundtrip` may differ in the last digit of a float.
    assert_eq!(back.notes.len(), perf.truth.notes.len());
    assert_eq!(back.jumps.len(), perf.truth.jumps.len());
    for (a, b) in back.notes.iter().zip(&perf.truth.notes) {
        assert_eq!(
            (a.event_index, &a.note_id, a.measured),
            (b.event_index, &b.note_id, b.measured)
        );
        assert!((a.onset_s - b.onset_s).abs() < 1e-9 && (a.true_cents - b.true_cents).abs() < 1e-9);
    }
    let qn = presets::quiet_noise(2.0, 4);
    assert!(rms(&qn.samples) > 0.0 && rms(&qn.samples) < 0.002);
}

#[test]
fn different_piece_is_planned_from_the_other_score() {
    let (e, _s) = import("scale_g_major.musicxml");
    let other = import_full(&e, "other_piece.musicxml");
    let perf = presets::different_piece(2).perform(&other);
    assert_eq!(perf.truth.score_title, "Wandering Song");
    assert_eq!(perf.truth.notes.len(), 34);
}

// ----- the fixtures ------------------------------------------------------------------------------

#[test]
fn analysis_score_fixtures_import_cleanly() {
    let engine = test_engine();
    let mut counts = BTreeMap::new();
    for (name, bars, notes) in [
        ("double_stops.musicxml", 12, 50),
        ("other_piece.musicxml", 12, 34),
        ("suite_prelude.musicxml", 40, 640),
    ] {
        let score = import_full(&engine, name);
        assert!(
            score.summary.consistency.consistent,
            "{name}: {:?}",
            score.summary.consistency
        );
        assert!(score.summary.warnings.is_empty(), "{name}");
        assert_eq!(score.summary.measure_count, bars, "{name}");
        assert_eq!(score.summary.note_count, notes, "{name}");
        assert!(!score.unfolded.as_ref().unwrap().fallback);
        let lo = score
            .notes
            .as_ref()
            .unwrap()
            .iter()
            .map(|n| n.pitch.midi)
            .min()
            .unwrap();
        let hi = score
            .notes
            .as_ref()
            .unwrap()
            .iter()
            .map(|n| n.pitch.midi)
            .max()
            .unwrap();
        // Cello range: C2 (36) to A4 (81).
        assert!(
            (36..=81).contains(&lo) && (36..=81).contains(&hi),
            "{name}: {lo}..{hi}"
        );
        counts.insert(name, score.unfolded.unwrap().events.len());
    }
    assert_eq!(counts["double_stops.musicxml"], 40);
    assert_eq!(counts["other_piece.musicxml"], 34);
    assert_eq!(counts["suite_prelude.musicxml"], 640);
}

#[test]
fn double_stop_fixture_marks_exactly_twenty_simultaneous_notes() {
    let (_e, score) = import("double_stops.musicxml");
    let notes = score.notes.unwrap();
    let sim = notes
        .iter()
        .filter(|n| n.kind == NoteKind::Simultaneous)
        .count();
    assert_eq!(sim, 20);
}
