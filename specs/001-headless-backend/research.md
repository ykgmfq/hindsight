# Research: ML-assisted onset detection

Nothing here is adopted. It records what was measured, so a later feature can start from it.
ADR 0004 rejected CREPE for pitch. This asks a narrower question: could a small pretrained model replace or confirm the onset step, which is the heuristic part of segmentation (spectral flux plus pitch-change splits)?

## Candidate

Basic Pitch (Spotify, Apache-2.0), `nmp.onnx`, SHA-256 `2c3c1d144bfa61ad236e92e169c13535c880469a12a047d4e73451f2c059a0ec`, 230 KB.
- float32 weights (35 740 values in 24 tensors). The 77 `INT64` initializers are shape constants.
- Input: mono 22 050 Hz, windows of 43 844 samples. The CQT and harmonic stacking are inside the graph (`Conv`), so no front end is needed.
- Outputs per window: 172 frames of hop 256 (the same 11.6 ms grid as the pYIN tracker). `:2` onset and `:1` note, both 172×88 (one bin per semitone, A0 to C8), and `:0` contour, 172×264 (3 bins per semitone).
- Windows overlap by 30 frames. The hop is 141.27 frames, not 142, so frame times must be computed from sample positions. Concatenating 142-frame blocks drifts by 8.5 ms per window.
- Quantised in pitch (semitone or 33 cents) and in time (one frame). It cannot replace the pYIN pitch measurement. Only onset timing is in question.

## R1. It runs in pure Rust and is repeatable

Checked in the `hindsight-work` container on 14 s of audio (9 windows), against onnxruntime 1.32 as the reference.

| Runtime | Max difference | Time | Repeatable |
|---|---|---|---|
| `tract-onnx` 0.23.12 | 1e-6 | 0.65 s | bit-identical across runs, 1/3/8 threads, CPU pinning |
| `burn` 0.22.1 + `burn-import`, ndarray | 2e-5 | 2.1 s | same |
| `burn` 0.23.0-pre.3 + `burn-onnx`, `flex` | 1.4e-5 | 1.2 s | same |

- `burn-import` accepts the whole graph (24 distinct ops). Its generated code needs `burn-store` as a direct dependency. `flex` exists only in the 0.23 pre-release.
- Burn can fine-tune on cello data later. tract only runs models, but is faster and has fewer moving parts.
- Bit-identical output across thread counts is what ADR 0007 needs. A model or runtime change would still have to be covered by `analysis_version`.

## R2. Speed levers do not help

- The weights are float32. Quantising to int8 with onnxruntime's tools produced a model tract runs 4× slower (2.5 s), with posteriors off by up to 0.14 and onsets shifted by about 8 ms. The static (`QLinearConv`) variant does not load in tract (`QLinearConcat` is unimplemented). tract's `f32-to-f16` transform gives NaN output and runs 130× slower on this CPU.
- The CQT and harmonic stacking take 17 ms of 77 ms per window (26 of 32 convolutions). The heads take 61 ms with 6 convolutions. Replacing the CQT with the app's own FFT code would save at most about 22 % and would change the posteriors.
- The onset output needs 247 of the 248 nodes, because the onset branch consumes the contour and note stack. Stripping the other heads saves nothing.
- A GPU path was not tried. The model has 35 740 weights and the CPU runs it about 20× faster than real time. GPU results are not reproducible across drivers, which would break the digests.

## R3. Synthetic take: better on re-bowed repeats

A 14 s synthetic take with 23 notes: slow 70 ms attacks, 5.5 Hz vibrato, bow noise, a slur run, and four re-bowed repeats of one pitch 50 ms apart.

| | Found of 23 | Onset error | Other |
|---|---|---|---|
| Basic Pitch (onset ≥ 0.4, note activity ≥ 0.25 for 8 frames, 60 ms merge) | 23 | median 2 ms, p90 11 ms | 5 spurious: one mid-note, four in the silent tail |
| Current pipeline (`hindsight run`, matches plus extra notes) | 20 | median 14 ms, p90 16 ms | none; missed three of the four repeats |

The 11.6 ms frame grid bounds Basic Pitch's timing. Basic Pitch needs a voicing or energy gate for the silent tail.

## R4. Real take: no clear winner

A 113 s legato cello recording (not committed), stereo AAC track mixed to mono at 22 050 Hz, with no hand-labelled onsets. The current side ran the app's own pitch tracker, onset analysis and segmenter.

- Current pipeline: 143 notes. Basic Pitch at the default onset threshold 0.5: 166 events. At 0.4: 296.
- 105 events match within 80 ms. Pitch agrees within 75 cents on 89 of them, and 6 are an octave apart. Basic Pitch is a median 5 ms earlier (p10 −51 ms, p90 +30 ms).
- 38 events are only in the current output and 61 only in Basic Pitch. 22 of the 61 are the same pitch firing twice within about 100 ms.
- In the spectrograms each side misses some real transitions of the other. Basic Pitch missed visible changes near 41.6 s and 44.2 s at threshold 0.5.
- An energy-rise check did not separate the groups: the agreed events rise only 2 dB at the median, because legato changes have no amplitude dip.

The synthetic advantage on repeated pitches does not show on smooth legato playing, where the pitch-change rule already works.

## R5. Real performance of a known score: Basic Pitch finds more notes

A professional cello recording of the Prelude of Bach's Suite No. 1 (BWV 1007), 181 s, CC BY 4.0 (YouTube `qmKexpgtOC8`, Julie Sévilla-Fraysse for Music Covers & Creations, not committed). The score is the Mutopia Project edition (Schirmer 1916, public domain). Mutopia's own MIDI export drops and misorders notes, so the MIDI was compiled from its LilyPond source with LilyPond 2.24.4: 42 bars, 656 note onsets (16 per bar, plus the fermata bar, one eighth note and the final chord). The score is written an octave above the sounding pitch, so it was shifted down 12 semitones.

Each detector's events were aligned to the score as pitch sequences by edit distance, with timing ignored. An event counts when its pitch is within half a semitone, after the current detector's tuning offset of +2.5 cents. Precision is exact matches over events.

| | Events | Exact notes found of 656 | Wrong pitch | Missed | Extra events | Precision |
|---|---|---|---|---|---|---|
| Current pipeline | 711 | 526 (80 %) | 69 | 61 | 116 | 74 % |
| Basic Pitch, onset ≥ 0.5 | 905 | 572 (87 %) | 58 | 26 | 275 | 63 % |
| Basic Pitch, onset ≥ 0.4 | 1155 | 596 (91 %) | 54 | 6 | 505 | 52 % |
| Basic Pitch, onset ≥ 0.5, cleaned | 788 | 571 (87 %) | 50 | 35 | 167 | 72 % |

- The cleanup drops events outside C2 to C6 and merges a repeated pitch within 120 ms. It was chosen after seeing the numbers on this one take. It would hurt pieces with deliberate repeated notes, which is the case Basic Pitch won in R3.
- Of the 656 notes, 27 are missed by both, 103 only by the current pipeline and 57 only by Basic Pitch. The current pipeline's misses cluster in bars 2, 4, 18, 33 and 41. Basic Pitch's cluster in bars 21, 27 and 29.
- Timing proxy: among consecutive matched sixteenths, an onset's interval to its neighbour differs from the local median by 46 ms (current, p90 154 ms) and 35 ms (Basic Pitch, p90 104 ms). The player's own rubato inflates both, so this only shows that the current detector is not better.
- Order-only alignment cannot tell a late onset from an early one, and the app's own aligner (ADR 0005) was not run, because it needs a MusicXML score.

## R6. Through the app's own aligner, the extra events cost more than the found notes gain

The same Prelude and take, with the score as MusicXML (656 notes in 42 measures, spelling taken from the LilyPond source so the intonation reference sees Eb and Bb). The take went through the real `hindsight run` pipeline: pYIN, alignment (ADR 0005), confidence and report. For Basic Pitch, a copy of the code took the segmenter's onsets from a file, set each note's end to the next onset, and measured pitch with the segmenter's own rule (median of the stable part of the pYIN track). Only the onset step differs. The copy gives the same result digest as the unmodified binary when the file is not given.

| Onsets from | Outcome | Alignment confidence (threshold 0.60) | Correct | Wrong pitch | Extra | Missed |
|---|---|---|---|---|---|---|
| Current segmenter | analysed | 0.66 | 597 | 36 | 78 | 106 |
| Basic Pitch ≥ 0.5, cleaned | `low_confidence` | 0.49 | 602 | 53 | 115 | 94 |
| Basic Pitch ≥ 0.4, cleaned | `low_confidence` | 0.38 | 619 | 70 | 210 | 59 |

- Basic Pitch's onsets find slightly more correct notes, but the extra and wrong-pitch events break the runs of six consecutive correct matches that the confidence rule counts. The take is then rejected and no report is produced.
- Even the current segmenter is close to the threshold on this take (0.66, eight jumps), so a professional recording of a fast piece is already a hard case for the aligner.
- Not tested: the stronger cleanups that would reduce extras (merging same-pitch events while the pYIN track stays continuous, gating on voicing), and a combination that adds Basic Pitch onsets only where the current segmenter finds none. R5 suggests a hybrid is where the gain is, and R6 shows a plain replacement is not.

## R7. More takes: Basic Pitch is not uniformly better

Seven more Creative Commons recordings of the same Prelude were fetched (YouTube, CC BY, not committed); four more downloads were refused with HTTP 403. Only two are cello in G major. Three turned out to be the D-major version (shifting Basic Pitch's pitches down 7 semitones aligns 450 to 540 of 654 notes), and two more scored 108 and 78 of 654 unshifted and were not examined further. All five were dropped. The app's aligner failed on the three D-major ones whichever onsets it got.

Order-only pitch alignment as in R5 (exact notes found of 654, precision in brackets), but without the tuning offset, so the first row differs slightly from R5:

| Take | Current | Basic Pitch ≥ 0.5, cleaned | Basic Pitch ≥ 0.4, cleaned |
|---|---|---|---|
| Sévilla-Fraysse | 522 (73 %) | 565 (72 %) | 586 (63 %) |
| Hathout (`T80lj3jExrs`), a beginner five months into cello | 509 (86 %) | 327 (59 %) | 406 (55 %) |
| Thiedemann (`s5tVE_4Cdvo`), live | 414 (70 %) | 486 (77 %) | 491 (69 %) |

- Basic Pitch finds more of the notes on two of three takes, but on the beginner it finds 180 fewer and gets 205 pitches wrong against 69. The cause was not found. Intonation is not it: the beginner's median deviation is 7 cents and only 5 % of notes are over 30 cents off. R11 finds most of the pitch errors are a decoding artefact.
- The beginner is the app's intended user. Basic Pitch was developed and measured on other material, so one take is a warning, not a result.

## R8. Two onset strategies that keep the segmenter, through the aligner

Both change only the onset list. Pitch is still measured from the pYIN track. Confidence is the aligner's (threshold 0.60). "Replace" is Basic Pitch ≥ 0.5, cleaned as in R5.

- **Blind hybrid**: add a Basic Pitch onset (≥ 0.5, cleaned) wherever the segmenter has none within 150 ms. On the Prelude take, none of 18 combinations of threshold (0.5, 0.4), window (60, 100, 150 ms) and admission rule beat the segmenter alone (0.659). The best reached 0.648, with the widest window and the 0.5 threshold; tighter windows add more events and lower confidence. Admitting an event only when its pitch differs from the segmenter's note was no better.
- **Score-informed recovery**: align once with the segmenter's onsets. For each run of missed score events between two matched ones, search Basic Pitch events (≥ 0.4) in that time gap for the pitch the score expects there, in order, and add them. Align again.

| Take | Segmenter | Replace | Blind hybrid | Recovery (added) |
|---|---|---|---|---|
| Sévilla-Fraysse | 0.659 | 0.488 low | 0.641 | 0.695 (+54) |
| Hathout | 0.623 | 0.291 low | 0.620 | 0.647 (+51) |
| Thiedemann | 0.396 low | 0.360 low | 0.455 low | 0.415 low (+41) |
| Synthetic, easy (R9) | 0.936 | 0.944 | 0.947 | 0.957 (+34) |
| Synthetic, hard (R9) | 0.369 low | 0.296 low | 0.439 low | 0.446 low (+52) |

- Recovery raises confidence on all five takes (+0.02 to +0.08) and never lowers it. The gain is small. On the Prelude take it adds 54 onsets for 13 more correct notes (597 to 610), and on the beginner's take 51 for 2 (500 to 502). No take crosses the threshold because of it.
- Replacing is worse than the segmenter on every real take. The blind hybrid is about 0.02 below it on two and above it on one, so it is not an improvement either.
- Most of what the aligner reports as missed is not a detector miss. On the Prelude take 106 are missed: 41 single notes, 7 in runs of two or three, and 58 in five runs of 7 to 18, which are passages the aligner jumped over. Only the 48 in short runs look like detection gaps, and recovery's 54 added onsets target about those.

## R9. Synthetic Prelude with known onsets: Basic Pitch is closer to the true onset

The score was rendered as a cello-like take: 654 notes at 66 beats per minute with rubato, vibrato, bow noise and reverb (easy: 10 ms onset jitter, 0.4 s reverb; hard: 20 ms, 1.4 s and stronger rubato). Slurred notes (40 % easy, 70 % hard) have no gap and a 12 to 20 ms attack. Detached notes have 30 to 70 ms (easy) or 60 to 140 ms (hard) attacks. Truth is the instant the note starts, and error is measured on notes the aligner matched correctly, then centred on the median because a constant offset cancels in the rhythm fit.

| | Notes matched | Bias | Centred median / p90 | Within 20 ms |
|---|---|---|---|---|
| Easy, segmenter | 594 | +24 ms | 13 / 33 ms | 68 % |
| Easy, Basic Pitch (replace) | 612 | +8 ms | 6 / 20 ms | 90 % |
| Hard, segmenter | 339 | +55 ms | 38 / 92 ms | 26 % |
| Hard, Basic Pitch (replace) | 350 | +12 ms | 14 / 119 ms | 61 % |

- The segmenter reports onsets late by roughly half the attack time, and its error grows with slow attacks. Basic Pitch's median is better in both cases, but on the hard take its worst notes are further out (p90 119 against 92 ms).
- Recovery and the blind hybrid keep the segmenter's timing for almost every note (bias +24 and +50 to +55 ms), so they gain nothing here.
- This is a synthetic test with one definition of "onset". A listener's perceived onset lies after the physical start of a slow attack, so which side is closer to the right answer for rhythm feedback is not settled.

## R10. Cost

- Time: `hindsight run` on the 181 s Prelude takes 2.3 s (debug profile with `opt-level = 2`). Basic Pitch with tract is 72 ms per window. At about 110 windows that is about 8 s (derived from R1, not measured end to end), roughly four times the current analysis.
- Dependencies: a tract-only project locks 124 packages (the workspace has 266 packages). Burn locks 693. The workspace denies `unsafe_code`, which applies to its own code, not to dependencies.
- The model file is 230 KB.

## R11. Why Basic Pitch fails on the beginner: the decoding rule, and near-threshold onsets

Same three takes and the same order-only pitch alignment as R7, with the pitch measured from Basic Pitch's own events.

- The wrong pitches are harmonics. On the beginner's take the most common error is +12 semitones (60 notes), then +19 (33, the third harmonic). The same two dominate the other takes (+12: 40 on Thiedemann, 13 on Sévilla-Fraysse).
- The fundamental's onset is usually present, only weaker: in 88 of 99 of the beginner's octave and twelfth errors it peaks above 0.2 within 150 ms, with a median of 0.44. The decoding in the Reproduce section keeps the earliest of several events within 60 ms, so an earlier harmonic peak beats a stronger fundamental.
- Two alternative rules: keep the strongest event in the 60 ms window, or in addition drop an event 12, 19, 24 or 28 semitones above another within 100 ms whose posterior is at least 0.3 of its own ("harmonic-aware", the strongest-wins merge after that drop).

Exact notes found of 654 (precision in brackets), cleaned as in R5:

| Take | Current | First wins, 0.5 | Harmonic-aware, 0.5 | First wins, 0.4 | Harmonic-aware, 0.4 |
|---|---|---|---|---|---|
| Sévilla-Fraysse | 522 (73 %) | 565 (72 %) | 599 (78 %) | 586 (63 %) | 621 (72 %) |
| Hathout (beginner) | 509 (86 %) | 327 (59 %) | 380 (71 %) | 406 (55 %) | 475 (70 %) |
| Thiedemann | 414 (70 %) | 486 (77 %) | 535 (86 %) | 491 (69 %) | 566 (83 %) |

- The better rule helps every take and every threshold, and the beginner still finds fewer notes than the current pipeline (475 against 509).
- What remains on the beginner's take is onsets that are missing, not mislabelled. Basic Pitch at 0.5 finds no event within 100 ms for 155 of the segmenter's 590, against 55 of 711 and 41 of 588 on the other two. At the segmenter's pitch those onsets have a median posterior of 0.41, and 75 % are above 0.3, so most are near misses of the threshold and not absent. They are over-represented below C3 on all three takes (38 to 58 % against 23 to 30 % of all notes). Why the beginner has three times as many was not found.
- The pipeline measures pitch from pYIN, so the harmonic errors matter only through which events survive the merge. Through the aligner (same method as R8, confidence threshold 0.60):

| Take | Segmenter | Replace (0.5) | Blind hybrid (0.5) | Recovery (0.4, added) |
|---|---|---|---|---|
| Sévilla-Fraysse | 0.659 | 0.527 low | 0.639 | 0.688 (+53) |
| Hathout | 0.623 | 0.313 low | 0.620 | 0.653 (+57) |
| Thiedemann | 0.396 low | 0.410 low | 0.464 low | 0.423 low (+48) |

- This is the R8 result again within 0.01 for recovery and the blind hybrid, and replacing is still rejected on both takes the segmenter passes. R5 to R8 therefore stand, and the earlier decoding was not what decided them. R3's synthetic take and R9 were not rerun.

## R12. Allemande: the legato movement

The Allemande of the same suite, as MusicXML (458 notes, 32 bars in 2/2 with a one-sixteenth pickup, G2 to G4 sounding). The Mutopia LilyPond source was dumped with `\displayMusic` to get resolved pitches and spelling. The score is the first voice only: seven bars have a second or third voice (chords), and 14 notes of 472 are dropped. The two grace notes are left out. The pitches match LilyPond's own MIDI export note for note, apart from the grace notes. Repeats are not written out, because the aligner handles a restart itself and gave the same confidence (0.5365) on a take with and without the repeated sections spelled out.

Seven CC BY recordings were fetched (YouTube, not committed). One was excluded: `Ii120dvFMA0` sounds about 11 semitones too high (median pitch 66.5 against 55 in the score), so it is not a cello. `wHqqov8pV7M` is 114 s, so a shortened or partial performance (110 notes missed). Onset sources and decoding as in R11 (harmonic-aware); confidence threshold 0.60.

| Take | Segmenter | Replace (0.5) | Blind hybrid (0.5) | Recovery (0.4, added) |
|---|---|---|---|---|
| `kwkGe-C8qHI` (FINALNET) | 0.537 low | 0.283 low | 0.494 low | 0.525 low (+44) |
| `nPsYjXdVLpU` | 0.532 low | 0.460 low | 0.533 low | 0.538 low (+60) |
| `ZxbbxoZI7oY` (Cello Outback) | 0.638 | 0.157 low | 0.609 | 0.644 (+13) |
| `HP_ycUCTLUc` | 0.521 low | 0.162 low | 0.294 low | 0.608 (+29) |
| `YYlYY-Ae7jY` | 0.368 low | 0.208 low | 0.314 low | 0.349 low (+45) |
| `wHqqov8pV7M` (partial) | 0.317 low | 0.073 low | 0.203 low | 0.441 low (+31) |

- Even the current segmenter passes one take of six. The repeated sections and the dropped chord notes (played, so counted as extra notes) probably account for much of this, but it was not isolated.
- Replacing the onsets is worse than the segmenter on all six, by 0.07 to 0.48. The blind hybrid is lower on five and level (+0.001) on the sixth.
- Recovery is the only variant that ever gains, and this time it also loses: up on four takes (+0.006 to +0.12), down on two (−0.011 and −0.019). It lifts `HP_ycUCTLUc` over the threshold (0.521 to 0.608, extra notes 92 to 79).
- Correct notes found goes up with the hybrid on all six (for example 623 to 665 and 389 to 418), so more notes are found but the extras cost more.

A synthetic Allemande with known onsets (the R9 renderer, 70 beats per minute, 458 notes, no chords), through the aligner:

| | Confidence | Bias | Centred median / p90 | Within 20 ms |
|---|---|---|---|---|
| Easy, segmenter | 0.945 | +25 ms | 8 / 24 ms | 82 % |
| Easy, Basic Pitch (replace) | 0.978 | +11 ms | 7 / 23 ms | 86 % |
| Hard, segmenter | 0.699 | +55 ms | 28 / 68 ms | 35 % |
| Hard, Basic Pitch (replace) | 0.676 | +11 ms | 13 / 68 ms | 60 % |
| Hard, recovery | 0.820 | +53 ms | 31 / 74 ms | 35 % |

- This agrees with R9: Basic Pitch's onsets sit closer to the true start, and the segmenter is late by about half the attack time. The two share the same p90 on the hard take.
- Without chords and repeats, replacing passes on both synthetic takes, so the real takes' rejection comes from the performance and the score mismatch, not from a general fault in the onset list.
- Recovery raises the hard take's confidence by 0.12 but leaves the timing as it was.

## Summary

- A model gives better onset timing on synthetic playing (R9) and finds more notes on two professional takes (R5, R7). On a beginner's take it finds fewer than the current pipeline (R7).
- As the only source of onsets it makes the app reject both real takes the current pipeline accepts (R6, R8).
- Score-informed recovery never lowered confidence on the Prelude takes (R8) and its gain is small. On the Allemande it lowered it on two of six (R12).
- The Allemande (R12) gives the same picture: replacing the onsets is rejected on all six real takes, recovery moves confidence by −0.02 to +0.12, and on a synthetic take with known onsets Basic Pitch's timing is again closer.
- Nothing here shows a gain large enough to justify a four-fold slowdown and 120 more crates now.

## Open

- Hand-labelled onsets on real takes are still needed for timing. R5 measures which notes are found and R9 uses a synthetic truth.
- Why Basic Pitch's onsets are lower on the beginner's take is still unknown (R11 rules out the octave errors as the main cause). Another beginner or intermediate take would show whether it is that player, that room or that class of player.
- Prelude and Allemande were tried (R12), both in G major and both with the first voice only. The Sarabande, the slowest movement and the one the heuristic segmenter was designed for, was not. It has chords and several voices throughout, so the first-voice score would lose much more than in the Allemande.
- Why the segmenter itself passes only one Allemande take of six was not isolated. Scoring the chord notes as played, and checking how the aligner counts repeated sections, would show how much of it is the score.
- Recovery needs the first alignment's result, so it costs a second alignment pass. A cheaper way to use the same idea is to bias the aligner with the posteriors instead of editing the onset list. That was not tried.
- If Basic Pitch is adopted, it should add onsets to the existing segmentation and not replace it. The weights, the runtime version and the decoding thresholds would be pinned in `analysis_version`.

## Reproduce

Model: `https://github.com/spotify/basic-pitch/raw/main/basic_pitch/saved_models/icassp_2022/nmp.onnx`. Decoding rules for the numbers above: per-pitch peaks of the onset output, kept when the note output averages above 0.25 over the next 8 frames, with events within 60 ms merged across pitches (the earliest kept; R11 compares other rules). "Cleaned" drops events outside C2 to C6 and merges a repeated pitch within 120 ms.
