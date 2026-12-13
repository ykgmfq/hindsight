# Research: Headless Backend

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-13

Each entry gives a **Decision**, a **Rationale** and the **Alternatives considered**. Entries R1–R3 settle the
stack. R4–R20 settle the design questions the spec leaves to the plan. No `NEEDS CLARIFICATION` remains.

---

## R1. Implementation language: Rust (compiled language required)

- **Decision**: The backend is written in Rust (stable, edition 2024). The toolchain is pinned in
  `rust-toolchain.toml` to the latest stable release when implementation starts. It ships as one native binary,
  `hindsight`.
- **Rationale**: The user requires a compiled language. Rust gives:
  - an in-process library API (R2) that a later Rust GUI, or a GUI in a webview such as Tauri, embeds directly;
  - real threads with no GIL, so analysis can run beside request handling (FR-022) without a process pool;
  - deterministic numerics with no hidden parallelism (FR-012), as long as the analysis code is single-threaded;
  - memory-safe bindings to FFmpeg, a C library that parses untrusted media.

  At 5 minutes of audio the whole pipeline is far inside SC-003.
- **Constitution impact**: The constitution proposes a Python backend (librosa/pYIN). It requires any deviation to
  be recorded in the plan, and this one is recorded in [plan.md](./plan.md) (Constitution Check and Complexity
  Tracking). The pYIN algorithm is kept and implemented natively (R6), so the constitution's choice of *algorithm*
  still holds. Only the language changes.
- **Alternatives considered**:
  - **Go**: a simpler language, but a weak DSP ecosystem (FFT, resampling) and FFmpeg only through cgo.
  - **C++**: native FFmpeg and full control, but no memory safety when parsing untrusted XML and media, and
    heavier build tooling.
  - **Swift, Kotlin/Native**: less mature on Linux for this domain.
  - **Python + librosa**: the constitution's proposal, excluded by the user's requirement.

## R2. Programmatic contract: an in-process Rust library API (no IPC)

- **Decision**: The backend is the library crate **`hindsight-core`**. Its public API is the contract (FR-002), and
  its main type is `Engine`, a cheap-to-clone, thread-safe (`Send + Sync`) handle over the in-memory state.
  - **Methods**: `import_score`, `scores`, `score`, `set_review_status`, `create_take`, `attach_media`, `take`,
    `takes`, `set_rating`, `start_analysis`, `analysis`, `analyses`, `take_report`, `aggregate_report`, `report`,
    `settings` and `set_settings`. The full list is in [contracts/engine-api.md](./contracts/engine-api.md).
  - **Data types**: all are plain data types that derive `serde::Serialize`. Their JSON form is specified in
    [contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json), so a later GUI can hand them
    straight to a webview, and the CLI prints them unchanged.
  - **Errors**: one `hindsight_core::Error` type with a stable, `#[non_exhaustive]` `ErrorKind` (`TakeNotComplete`,
    `NoAudioTrack` and so on). Each kind has a stable snake_case `reason` string in its JSON form.
  - **Versioning**: the crate follows semver, and `hindsight_core::API_VERSION` is reported in every serialised
    document. Within 1.x, changes are additive only.
  - **Files are passed by path**, because the caller shares the process (R20).
  - **Long-running work (FR-022)**: `start_analysis` queues the job on the engine's own worker thread and returns its
    `AnalysisId` at once. `analysis(id)` returns the state and progress at any time, from any thread, and never
    blocks on the job. Jobs belong to the engine, not to the caller: dropping the caller's handle, closing a view, or
    the calling thread ending does not cancel them. They run as long as the engine lives.
  - **Blocking methods**: `import_score` and `attach_media` (a file copy) block and are documented as such. A GUI
    calls them off its UI thread, and they take no global lock, so other calls are never held up.
- **Scripts (FR-002, SC-001)**: the binary crate **`hindsight-cli`** is a thin layer over the same API. Since state
  lives only in memory, one invocation runs one whole workflow:

  ```text
  hindsight run --score PATH [--sidecar PATH] [--provenance K] --take PATH [--take PATH …] [--rating R …] [--ear-training]
  ```

  That command imports, attaches, analyses and reports, and prints one JSON document. There are also inspection
  commands (`hindsight score PATH`, `hindsight info`). Rust programs can instead depend on `hindsight-core` directly,
  as `crates/hindsight-core/examples/score_to_report.rs` shows.
- **Rationale**:
  - The GUI is expected to live in the same process (user's direction), so any IPC (HTTP, a Unix socket, D-Bus)
    would be a layer with no remote party. Principle V says to prefer the simplest design.
  - A library API has no listener at all, so there is nothing to secure against other processes, web pages or users
    (R19). It also needs no serialisation round-trip and no async runtime.
  - Keeping every type serialisable means a front end in a webview (for example OpenSheetMusicDisplay in Tauri), or
    a native Rust GUI, can be built on it unchanged.
- **Spec wording to adjust**: FR-022 says analysis must be "queryable after the client disconnects, while the backend
  keeps running", which assumes a client and a server. With the engine in-process, the requirement is met as
  intended: jobs are not tied to the caller, are queryable from any thread, and run for as long as the engine lives.
  The suggested rewording is: "…MUST be queryable at any time by any part of the client, and MUST continue
  regardless of what the requesting part of the client does, while the engine is running."
- **Alternatives considered**:
  - **HTTP/JSON on 127.0.0.1**: an HTTP stack, Host and Origin defences, and an upload protocol, all for a client in
    the same process.
  - **JSON-RPC over a Unix socket (daemon)**: simpler than HTTP but still IPC. It is only worth having if a client
    ever runs in a *different* process. If that happens, a thin adapter can expose this same API without changing it.
  - **A C ABI (`cdylib`)**: only needed for a non-Rust host. It can be added later as an adapter.
  - **Event callbacks or channels for progress**: polling `analysis(id)` is enough for a GUI at about 10 Hz. A
    lifecycle-event channel (carrying no performance data) can be added later as an additive change.

## R3. Media decoding: FFmpeg via `ffmpeg-next`

- **Decision**: Decode take files with FFmpeg's libavformat, libavcodec and libswresample through the
  **ffmpeg-next** crate (9.x, which supports FFmpeg 6–8), linked dynamically to the system FFmpeg. Only the audio
  stream is demuxed and decoded. Video packets are dropped unread, so FFmpeg builds without patented video decoders
  (such as Fedora's `ffmpeg-free`) are enough.
- **Rationale**: The spec asks for "any common audio or video format a general multimedia decoding library can
  read". FFmpeg is that library. Above all, it decodes **WebM/Opus**, which is what browser `MediaRecorder` produces
  and so what the later front end will send, as well as MP4/MOV (AAC), MKV, MP3, FLAC, WAV, Ogg and others. The
  FFmpeg version (`libavcodec` version string) is recorded in every analysis, because decoder output is part of the
  determinism boundary (R16).
- **Alternatives considered**:
  - **symphonia (pure Rust)**: no system dependency, but its 0.6 feature list has **no Opus** decoder, so browser
    recordings would fail.
  - **rsmpeg**: thinner bindings, tied to a single FFmpeg major version, and last released 2025-08.
  - **libmpv (for example through the `libmpv2` crate)**: a playback library built on top of FFmpeg.
    - It can read no format FFmpeg cannot, so it adds a layer without removing the FFmpeg dependency.
    - It has no direct API for pulling decoded sample buffers. PCM can only be had through its file-output modes
      (`--ao=pcm` or `--o=`) and then read back.
    - Its playback-oriented filters and resampler defaults are extra state to pin for determinism (R16).
    - Its one advantage, ready-made default-track selection, takes a few lines on FFmpeg (R20).

    Rejected for analysis decoding under Principle V (simplest design). It remains a reasonable candidate for take
    *playback* in the later front end.
  - **Bundling a static FFmpeg build**: larger binary and licensing questions, so deferred to packaging.

## R4. MusicXML parsing and score model

- **Decision**: Parse with **roxmltree** (a read-only DOM) and read compressed `.mxl` with the **zip** crate
  (`META-INF/container.xml` names the root file). The DTD is never fetched or resolved. The score is held in its
  own model (see [data-model.md](./data-model.md)) with exact rational time (`num-rational` `Ratio<i64>`, in
  quarter notes), so that per-part `<divisions>` changes and tuplets stay exact.
- **Part selection**: if the file has one part, use it. Otherwise use the part whose `<part-name>` or
  `<instrument-name>` matches `cello`, `violoncello` or `vc.` (ignoring case). If that is still ambiguous, reject
  with `ambiguous_part` unless the client passes `part_id`.
- **Normalisation**: Tied notes are merged into one sounding note. `<chord/>` notes, and notes in different voices
  whose onsets coincide, are marked `simultaneous` (spec clarification on double stops). Grace notes are
  `optional`: they may be matched, but they are never measured. Notes with trills, tremolo or `<harmonic>` are aligned
  but excluded from intonation measurement, and each exclusion is counted by reason. `<transpose>` is honoured.
- **Rationale**: roxmltree is small, fast and safe, and never touches the network. Owning the model keeps the
  unfolding, consistency and marking logic testable and deterministic.
- **Alternatives considered**:
  - **quick-xml**: a streaming parser, more code for random access.
  - **Existing MusicXML crates**: immature, and they do not cover repeats, endings and technical markings.

## R5. Consistency check (FR-006)

- **Decision**: Each measure's length is the latest end time across its voices, counting notes, rests, `<forward>`
  and `<backup>`. That length is compared with the active time signature:
  - **Overfull** measures are always an issue.
  - **Underfull** measures are allowed only when the measure has `implicit="yes"`, is the first measure (a pickup) or
    the last measure, or forms a pair with an adjacent underfull measure across a repeat barline, double barline or
    ending boundary whose lengths add up to one full measure.
  - Measures under `<senza-misura>` are not checked.

  Each issue lists the measure number, the voice, and the expected and actual lengths. A score with any issue has
  `consistency.consistent = false`, and every analysis request against it is refused with `score_inconsistent`.
- **Rationale**: This follows Principle VI and FR-006 literally while accepting standard engraving practice
  (pickups, measures split around repeats). The fix for an inconsistent score is to correct it and import it again,
  because a score's content never changes after import.

## R6. Pitch tracking: native pYIN plus continuous refinement

- **Decision**:
  - **Input**: mono f32 audio at **22 050 Hz**. FFmpeg's swresample downmixes and resamples it, and the math
    then runs in f64.
  - **pYIN** (Mauch & Dixon 2014) is implemented in-crate. Settings: frame 2048, hop 256 (11.6 ms), fmin 50 Hz,
    fmax 1 800 Hz, 100 thresholds with a Beta(2, 18) prior, and an HMM over 10-cent pitch bins with
    voiced/unvoiced states, decoded by Viterbi with a banded transition matrix. librosa's defaults serve as the
    reference behaviour.
  - **Refinement**: pYIN's output is quantised to 10-cent bins (librosa `resolution=0.1`, confirmed in research).
    For each voiced frame, the YIN trough nearest the pYIN period is refined with **parabolic interpolation** to
    give a continuous f0.
  - **Note pitch**: the median refined f0, in cents, over the note's stable part (dropping the first 20 % or
    50 ms, whichever is longer, and the last 10 %).
  - **FFT** work for the YIN difference function uses **realfft** (on rustfft).
- **Rationale**:
  - pYIN is the constitution's named algorithm, and it is robust to octave errors on the cello's low register.
  - The 10-cent quantisation alone could use up the whole 5-cent tolerance of SC-005. Parabolic YIN refinement
    gives sub-cent resolution on steady tones.
  - The median over the stable part centres symmetric vibrato.
  - fmin 50 Hz leaves room for a low C2 (65.4 Hz) played up to about 4 semitones flat.
- **Alternatives considered**:
  - **The `pyin` crate**: a librosa port last released 2024-07, with the same 10-cent quantisation and an ndarray
    dependency. Owning about 400 lines is simpler to keep deterministic.
  - **CREPE**: needs a neural-network runtime and model weights. Too heavy for "no GPU", and it adds an ML
    dependency.
  - **Plain YIN**: more octave errors and no voicing model.

## R7. Onset detection and note segmentation

- **Decision**: Performed notes are segmented from the refined f0 track and a spectral-flux onset envelope (realfft,
  log-magnitude, half-wave rectified, with an adaptive median threshold).
  - **Boundaries**: a new note starts at a voicing onset, at a pitch change of more than 50 cents held for at least
    3 frames, or at an onset-envelope peak inside a voiced stretch. The last case catches re-bowed repeated pitches.
  - **Onset time**: the nearest envelope peak within ±50 ms of the boundary, traced back to the preceding envelope
    minimum (the start of the attack).
  - **Segments**: each one carries its onset, offset, median cents and voiced share.
- **Rationale**: Bowed legato often lacks a sharp energy onset, so pitch change is the main cue, and the envelope
  covers repeated notes. Tracing back to the attack start matches how ground truth is defined in the synthetic
  fixtures (R18). Hop 11.6 ms is well inside the 20 ms tolerance of SC-005.

## R8. Tuning offset, including takes more than a semitone off

- **Decision**:
  1. A **coarse offset** is the circular mean of (frame cents mod 100), weighted by voiced probability, which gives a
     value in (−50, +50].
  2. A first-pass alignment (R9) runs for each candidate `coarse + 100·k` with k ∈ {−2…+2}. The candidate with the
     highest alignment confidence is kept.
  3. The **final offset** is the median, over correctly matched measured notes, of
     (measured cents − reference cents) (R10).

  The final offset is reported once per take as cents from A4 = 440 Hz. Per-note deviations are measured after it
  is removed (FR-013).
- **Rationale**: This handles offsets up to ±250 cents (the spec's edge case is "more than a semitone off"). Because
  the reference is anchored at A (R10), the median is directly the player's A relative to 440 Hz, and the 3-cent
  check in SC-005 can be tested.

## R9. Alignment to the unfolded score, robust to repeats, restarts, skips and wrong notes

- **Decision**: Alignment is a dynamic-programming (Viterbi) pass over the pair (performed note j, unfolded score
  event i).
  - **Transitions** from i:
    - advance to i+1;
    - stay at i (an extra performed note);
    - skip forward by up to 3 events, with a penalty per skipped note;
    - **jump** to the start of any measure in the unfolded sequence, backward (a restart, or a repeat the score
      lacks) or forward (a skipped passage, or a repeat the score has but the player did not take), at a fixed
      penalty.
  - **Emission cost**: a robust (Cauchy) cost on the distance in cents between the measured pitch, after the
    candidate offset, and the reference pitch. `simultaneous` events and grace notes act as wildcards and are
    skipped or absorbed at no cost, so double stops do not break the alignment.
  - **Second pass**: a log-ratio cost compares the performed inter-onset interval with the scored one, scaled by the
    global tempo from the first pass. This tells apart repetitive figures such as scales and arpeggios.
  - **Jump search**: jumps to measure starts use a running minimum, so the cost is O(N·M). For 1 500 performed
    notes and 3 000 unfolded events that is about 4.5 M cells, a few milliseconds.
  - **Tie-breaking**: always the lowest index, so the result is deterministic.
- **Wrong notes**: an aligned pair whose deviation exceeds ±50 cents, so that it sits nearer a different semitone,
  is `wrong_pitch`. It is kept for rhythm and excluded from intonation. Performed notes with no score event are
  `extra`. Score events that were passed over are `missed`.
- **Rationale**: Principle II and FR-011. A missing or invented repeat from OMR only costs one jump, so alignment
  never depends on repeats having been recognised correctly (FR-007).
- **Alternatives considered**:
  - **Plain DTW**: monotonic, so it cannot follow a restart.
  - **Chroma-based JumpDTW at frame level**: coarser timing, and it does not separate notes.
  - **An HMM score follower**: built for real time, which is not needed here, and its causal form is less accurate.

## R10. Intonation reference: "melodic intonation" (FR-013)

- **Decision**: The one fixed reference is `melodic-pythagorean-a`, version 1. It is shown to users as "Melodic
  intonation (Pythagorean, spelling-aware, anchored at A)".
  - Each note's reference is equal temperament plus **1.955 cents × k**. Here k is the note's distance in fifths
    from A on the line of fifths, taken from its **written spelling**: F=−1, C=0, G=1, D=2, A=3, E=4, B=5, plus 7
    × alter, minus 3.
  - Examples: C♯ is +7.8 cents, D♭ −15.6, F −7.8, E +2.0, and the open strings C, G, D and A sit at −5.9, −3.9,
    −2.0 and 0.
  - Every report names the reference and its version.
- **Rationale**:
  - This is the textbook string player's melodic (expressive) intonation. Sharps and leading tones are high, flats
    are low, and the open strings fall where pure fifths tuned from A put them. That is not plain equal temperament
    (Principle III).
  - It is context-aware through the notated spelling. The score's key and melodic function decide whether a pitch
    is written C♯ or D♭.
  - It is deterministic, needs no harmonic analysis, and the cello's tuning practice makes the anchor at A natural.
- **Known limits**: There is no adjustment for harmonic (just) context, such as the lower third over a drone. That
  belongs to a later reference version, and versioning the reference keeps old reports interpretable.
- **Alternatives considered**:
  - **5-limit just intonation relative to the tonic**: needs key and harmony inference, which is error-prone on OMR
    scores.
  - **A fixed "high leading tone" rule only**: too narrow.

## R11. Rhythm: tempo-normalised onset deviation and drift per section (FR-014)

- **Decision**:
  - **Tempo unit**: quarter notes per minute (`tempo_qpm`), which is unambiguous in every metre.
  - **Runs**: matched notes, correct or wrong pitch, are split into *runs* (contiguous alignment between jumps) and
    intersected with *section passes* (R12).
  - **Fit per run**: onset_seconds = a + b·beat + c·beat² by least squares. With 3 notes the fit is linear. With
    fewer, the notes count as `rhythm_unfitted`.
  - **Per-note deviation**: the residual in ms, so a gradual drift is absorbed by the fit and not counted as
    note-by-note error (User Story 4, scenario 4).
  - **Overall tempo**: a pooled linear fit with a separate intercept per run.
  - **Drift per section pass**: the start and end tempo from the fit's derivative, `drift_percent` =
    (end/start − 1)·100, and the pass's mean tempo relative to the overall tempo.
- **Rationale**: This is the simplest model that removes the overall tempo (Principle III) and a smooth drift, and
  keeps the short-scale rushing and dragging the player can act on. Restarts never stretch a fit across a jump.

## R12. Sections (FR-014)

- **Decision**: A new section starts at a measure that:
  - carries a `<rehearsal>` mark (the label is its text);
  - follows a double or final barline (`light-light`, `light-heavy` or `heavy-light`);
  - carries a section title, meaning a `<words>` direction at offset 0 that is bold (`font-weight="bold"`) and not a
    known tempo or expression term (the label is its text).

  A score with no marks is one section, "Whole piece". Sections without a label are named by their measure range
  ("mm. 17–32"). A section's passes are its occurrences in the unfolded order. Take reports list drift per pass, and
  aggregates group per section.
- **Rationale**: This follows the spec's clarification (the score's own markings only). The bold-words rule is the
  usual engraving convention and is deterministic. Repeat barlines are not section boundaries in themselves.

## R13. String, fingering, position and shifts (FR-015)

- **Decision**:
  - **String**: only from `<technical><string>` (1 = A, 2 = D, 3 = G, 4 = C on the cello).
  - **Fingering**: from `<technical><fingering>`, where 0 is an open string, and `<thumb-position/>`.
  - **Position** is derived only when both a string and a fingering are marked. With the hand closed (finger f at
    semitone x + f − 1), x = semitones above the open string − (f − 1) for f ≥ 1. The value x is mapped to the
    names half, I, II, II-ext, III, III-ext, IV, …, with thumb position when the thumb is marked. Open strings get
    the position `open`.
  - **Shift**: a note is `after_shift` when its position differs from that of the previous measured note in the
    same run.
  - **Exclusions**: Notes with no string marking are left out of the string groups. Notes with no position are left
    out of the position groups. Both counts are reported.
- **Rationale**: Markings only, as the spec's clarification requires. A closed-hand derivation is deterministic,
  and its approximation (extensions read as the next position) is documented in the report's `methods` block.

## R14. Grouping, sample counts and findings (FR-015, FR-016)

- **Decision**:
  - **Groups**: pitch (by spelling, such as `C#4`), string, position, section and subdivision. Subdivision is the
    note's offset within the beat of the time signature's denominator: `beat`, `1/2`, `1/4`, `3/4`, `1/3`, `2/3` or
    `other`.
  - **Statistics per group**: n, mean, median, standard deviation and standard error, for intonation (cents) and
    rhythm (ms).
  - **When a finding is made**:
    - intonation: n ≥ 8, |mean| ≥ 8 cents and |mean| > 2·SE;
    - rhythm: n ≥ 8, |mean| ≥ 15 ms and |mean| > 2·SE;
    - aggregates also need samples from at least 2 takes.
  - **Qualifiers**: "mostly on the A string" when at least 60 % of the samples share a string, and "after a shift"
    when at least 60 % are after a shift.
  - **Wording**: from fixed templates, for example "C#4 averages −18 cents, n=34, mostly on the A string after a
    shift."
  - **Order**: by |mean|/SE, then by key, so it is deterministic.
  - **Few samples**: below the thresholds no finding is made, and the report sets `low_sample: true` (edge case: no
    strong claims).
- **Rationale**: Principle IV and FR-016. Fixed thresholds keep findings reproducible and testable.

## R15. Alignment confidence and its threshold (FR-011a, SC-011)

- **Decision**: Confidence is the share of voiced performed duration covered by *anchored* matches. An anchored
  match is a correct-pitch match inside a run of at least 4 consecutive score-order correct matches. The fixed
  threshold is **0.60**. Below it, the analysis outcome is `low_confidence` with a reason (for example "only 23 %
  of the played notes follow the score"). Its report has no per-note deviations, and the take is left out of the
  aggregate.
  - **Calibration** is a planned task: on the fixtures, every take of the right piece (with restarts, skips and
    wrong notes) must score at least 0.80, and every take of a different piece at most 0.40. If the fixtures show
    otherwise, the constant is changed before release and `analysis_version` is bumped.
- **Rationale**: A take of a different piece can match single pitches by chance, but it rarely produces long runs in
  score order, so the measure separates the two cases sharply.

## R16. Determinism and re-runs (FR-012, SC-006)

- **Decision**:
  - Analysis is a pure function of: the media bytes, the score model, `analysis_version` (semver, including all
    constants and thresholds), the reference version, and the FFmpeg library version.
  - It runs single-threaded, with fixed FFT sizes, f64 math, and no randomness and no parallel reductions.
  - Floats are rounded when serialised: cents to 0.01, ms to 0.1, seconds to 0.0001.
  - Each result carries `result_digest`, the SHA-256 (via the **sha2** crate) of its canonical JSON.
  - A re-run always creates a new Analysis record. Identical inputs must give an identical digest.
- **Rationale**: SC-006 can then be tested by comparing digests. Recording the FFmpeg version explains any
  difference across machines.

## R17. Runtime architecture: in-memory state, media in a temp dir, one worker thread

- **Decision**:
  - **State**: everything lives in an in-memory registry (`HashMap`s behind one `RwLock`) for the life of the
    process, since persistence and deletion are out of scope.
  - **Media**: take files are copied from the client's path into a per-process temporary directory (**tempfile**)
    (mode 0700). The copies are read-only (0400), removed on shutdown, and the take reports their
    path so a client can read the stored file byte for byte.
  - **Jobs**: analysis jobs go through a FIFO channel to **one dedicated worker thread**. Progress is shared through
    the registry, by stage (`decoding`, `pitch`, `onsets`, `aligning`, `reporting`) and fraction.
  - **Concurrency**: `Engine` methods take only short-lived locks on the registry. A long call such as a media copy
    or a score parse runs without holding a lock, so concurrent calls from other threads are never blocked (FR-022).
  - **Shutdown**: when the last `Engine` handle is dropped, or on `Engine::shutdown()`, queued jobs are cancelled, the
    running job stops at its next stage boundary, the worker thread is joined, and the temp directory is removed.
- **Constitution impact**: The constitution proposes SQLite for takes and statistics. That is **deferred** with
  FR-019 (persistence is out of scope), and the deferral is recorded in the plan. The registry sits behind a
  `Store` interface so a later persistence feature can add SQLite.
- **Alternatives considered**:
  - **SQLite now**: storage semantics nobody asked for.
  - **Keeping media in RAM**: large videos (hundreds of MB) would bloat memory.
  - **A worker pool**: more complex, and a single local user rarely runs more than one job at a time.

## R18. Testing strategy and fixtures

- **Decision**: `cargo test` covers three levels:
  - **Unit tests** in each module, for parsing, unfolding, consistency, the reference, regression, alignment
    transitions and findings.
  - **Integration tests** in `crates/hindsight-core/tests/`, driving the public `Engine` API only, as a GUI would.
    These cover each user story's acceptance scenarios, concurrent calls from several threads, and the silence rule.
  - **CLI tests** that run the `hindsight run` binary end to end (SC-001).
  - **A contract test** that serialises every public result and error type and checks it against
    `contracts/hindsight-types.schema.json` (dev-dependency **jsonschema**). A public-API snapshot test fails
    whenever the API surface changes without a matching change to `contracts/engine-api.md`.

  Audio fixtures:
  - **Synthetic audio** is generated at test time by a seeded Rust synthesiser in `crates/hindsight-core/tests/support/synth.rs` (ChaCha
    noise via **rand_chacha**, WAV via **hound**). It produces harmonic tones with ADSR envelopes, vibrato, known
    per-note cents deviations, a known overall tuning offset, onset jitter, tempo drift, a restart, a skipped
    passage, wrong notes, double stops, silence, a different piece, and a long take for timing. A ground-truth JSON
    is written alongside.
  - **A handful of tiny committed media fixtures** (MP3, M4A, WebM/Opus, MP4 with audio, MP4 without audio, MKV with
    two audio tracks, a corrupt file) are made once with the `ffmpeg` command line. The commands are recorded in
    `crates/hindsight-core/tests/fixtures/media/README.md`.
  - **Generated WAVs** go to a temp dir. The repo's `.gitignore` ignores `*.wav`, so nothing generated is
    committed.
- **Rationale**: The constitution requires pitch and timing tests against known ground truth. Generating audio
  keeps the repo small and lets tests vary each parameter on its own.

## R19. Privacy, locality and request safety (FR-001, FR-020, SC-009)

- **Decision**:
  - **No listener and no sockets**: the backend is a library inside the caller's process (R2). It opens no socket of
    any kind, so nothing on or off the machine can reach it.
  - **Read-only access to the user's files**: score, sidecar and take paths are opened read-only and copied, and they
    are never written, renamed or deleted (FR-008). A path must be absolute and name a regular file, otherwise the
    call is refused with `invalid_path`.
  - **FFmpeg** opens files with `protocol_whitelist=file` and never sees a URL. The XML DTD is never fetched.
  - **No networking crates of any kind (servers, clients, async runtimes with networking) and no telemetry or
    crash-reporting crates** are allowed in the normal
    dependency tree, and a CI check on `cargo tree` enforces this.
  - **SC-009 test**: the end-to-end flow runs under `strace -f -e trace=socket,connect,bind`, and the test asserts
    that no `AF_INET` or `AF_INET6` socket is ever created. A second run inside `unshare -rn` (no network) must
    pass too.
  - **Off-machine use**: the provenance model has an `off_machine_uses` list. It is always empty in this feature,
    because the backend has no off-machine features.

## R20. Behaviours the spec leaves open, settled here

- **Score import by path**: `Engine::import_score` takes an absolute `path` to a `.musicxml`, `.xml` or `.mxl` file. If
  `sidecar_path` is not given, the backend looks for `<stem>.omr.json` next to the score, following the
  constitution's sidecar convention, and says whether it found one. The file bytes are read once and kept in
  memory.
- **Duplicate score imports**: identical bytes (by SHA-256) are refused with `duplicate_score`, naming the
  existing id. Same title but different content is accepted as a new score, and the response carries a
  `name_conflict` warning listing the existing ids. Nothing is overwritten.
- **Provenance for non-OMR scores**: the client declares `provenance` (`hand_authored` or `publisher_musicxml`) and
  may give an initial `review_status`, which defaults to `unreviewed` (the safe default). With an OMR sidecar,
  provenance is always `omr` with the tool and version, and the score **always starts `unreviewed`** (FR-004). Any
  review status recorded in the sidecar is kept as `sidecar_review_status` for information only. *Follow-up for the
  persistence feature:* decide whether a sidecar's recorded review should carry over.
- **Take media by path**: there are two steps. First, `create_take` creates a take in state `receiving`. Then
  `attach_media(take_id, path)` hands over the recorded file, which the caller has finished writing. The engine
  copies it into its own store while computing its SHA-256, and the call returns when the copy is done.
  - **Complete**: the take becomes `complete` only once the whole file has been copied, the source's size and
    modification time are unchanged between the start and the end of the copy, and an FFmpeg probe finds a decodable
    audio stream. While the copy runs, other threads see the take as `receiving`, and every request for data derived
    from it is refused with `take_not_complete` (User Story 2, scenario 2).
  - **Interrupted**: if reading fails, or the file changes during the copy because it is still being written, the
    partial copy is deleted and the take stays `receiving`, with `last_media_error = interrupted` or
    `source_changed`.
  - **Rejected**: an undecodable file (`undecodable_media`) or a file with no audio track (`no_audio_track`) is
    refused and its copy discarded, and the take stays `receiving`. A completed take's media cannot be replaced.
  - **Limits**: the size limit defaults to 4 GiB and the duration limit to 30 minutes. Both can be configured.
- **Audio track**: the first audio stream with the `default` disposition is used, or else the first audio stream.
  The stream index, codec, channels, language and title are reported on the take (edge case: several tracks).
- **Not analysable**: if the decoded audio is shorter than 1 s, peaks below −60 dBFS, or has fewer than 3 pitched
  notes, the outcome is `not_analysable` with a reason code (`too_short`, `silent`, `no_pitched_notes`,
  `decode_error`). The take is kept.
- **Report snapshots**: a take report is built for the take's latest successful analysis and the score's *current*
  review status. It is stored as an immutable record with its own id. Requesting it again returns the same record
  until either input changes. Older reports stay retrievable by id with the status they were built with (edge case:
  review status changes).
- **Ear training**: an engine setting, off by default (`Engine::set_settings`, or the CLI flag `--ear-training`).
  - **Gated report**: while it is on, a take report is refused with `rating_required` until a rating exists.
  - **Rating lock**: the rating can be set or changed until the take's report has first been returned. After that it
    is locked (`rating_locked`), so it stays a judgement made before seeing the report.
  - **Aggregates**: while ear training is on, unrated takes are left out of aggregates and counted
    (`excluded.unrated`), so an aggregate cannot leak an unrated take's figures.
- **Aggregates** use each take's latest successful analysis and list the analysis versions they used.
