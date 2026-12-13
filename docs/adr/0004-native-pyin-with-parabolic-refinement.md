# 0004. Native pYIN pitch tracking with parabolic refinement

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
Intonation must be measured to within 5 cents on cello recordings, down to C2 (65.4 Hz), and the tracker must be
deterministic and run on a laptop without a GPU. The constitution names pYIN or CREPE.

## Decision
Implement pYIN (Mauch and Dixon, 2014) in-crate, about 400 lines, with librosa's defaults as the reference
behaviour: frame 2048, hop 256 at 22 050 Hz (11.6 ms), fmin 50 Hz, fmax 1800 Hz, 100 thresholds with a Beta(2, 18)
prior, and a Viterbi-decoded HMM over 10-cent pitch bins with voiced and unvoiced states. FFTs use `realfft`.

pYIN output is quantised to 10-cent bins, which alone could consume the whole 5-cent tolerance. For each voiced
frame the YIN trough nearest the pYIN period is therefore refined with parabolic interpolation to give a continuous
f0. A note's pitch is the median refined f0 over its stable part (the first 20 % or 50 ms, whichever is longer, and
the last 10 % are dropped), which centres symmetric vibrato.

Notes are segmented from the refined f0 track plus a spectral-flux onset envelope. A new note starts at a voicing
onset, at a pitch change over 50 cents held for at least 3 frames, or at an envelope peak inside a voiced stretch
(this catches re-bowed repeated pitches). The onset time is the nearest envelope peak within 50 ms of the boundary,
traced back to the start of the attack, which matches how ground truth is defined in the synthetic fixtures.

## Alternatives considered
- **The `pyin` crate**: a librosa port with the same 10-cent quantisation and an ndarray dependency. Owning the code
  is simpler to keep deterministic.
- **CREPE**: needs a neural-network runtime and model weights. Too heavy for a no-GPU laptop and adds an ML
  dependency.
- **Plain YIN**: more octave errors and no voicing model.

## Consequences
- Sub-cent resolution on steady tones, robust to octave errors in the low register.
- The project owns and must test the tracker. Any change to these constants changes results and requires an
  `analysis_version` bump (ADR 0007).
- Hop of 11.6 ms is well inside the 20 ms onset tolerance.
