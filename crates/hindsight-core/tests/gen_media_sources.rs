//! Ignored generator for the walkthrough media fixtures. It writes two synthesised takes
//! of `scale_g_major.musicxml` as WAV files into the directory named by `HINDSIGHT_FIXTURE_OUT`:
//!
//! - `scale_g_major.wav`: a clean take of the whole piece;
//! - `scale_g_major_restart.wav`: a take that stumbles in bar 9 and restarts from its beginning.
//!
//! `tests/fixtures/media/make_fixtures.sh` transcodes them to `scale_g_major.m4a` and
//! `scale_g_major_restart.webm`, which are committed. Run it with:
//!
//! ```sh
//! HINDSIGHT_FIXTURE_OUT=/dir cargo test -p hindsight-core --test gen_media_sources -- --ignored
//! ```
mod support;

use std::path::{Path, PathBuf};
use support::performance::{PerformanceSpec, presets};
use support::*;

/// Low sample rate and a brisk tempo keep the committed files small.
const SAMPLE_RATE: u32 = 22_050;
const QPM: f64 = 132.0;

/// The directory that receives the WAV files, taken from `HINDSIGHT_FIXTURE_OUT`.
fn out_dir() -> PathBuf {
    let dir = std::env::var_os("HINDSIGHT_FIXTURE_OUT")
        .map(PathBuf::from)
        .expect("set HINDSIGHT_FIXTURE_OUT to the directory that receives the WAV files");
    std::fs::create_dir_all(&dir).expect("create output directory");
    dir
}

/// Perform the score and write the WAV file and its ground truth into `dir`.
fn write(spec: PerformanceSpec, score: &hindsight_core::Score, name: &str, dir: &Path) {
    let perf = spec
        .with_sample_rate(SAMPLE_RATE)
        .with_qpm(QPM)
        .perform(score);
    let path = dir.join(format!("{name}.wav"));
    synth::write_wav(&path, &perf.samples, perf.sample_rate);
    perf.truth
        .write_json(&dir.join(format!("{name}.truth.json")));
    eprintln!("wrote {} ({:.1} s)", path.display(), perf.duration_s());
}

#[test]
#[ignore = "generator: needs HINDSIGHT_FIXTURE_OUT"]
fn generate_walkthrough_takes() {
    let dir = out_dir();
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    write(presets::clean(21), &score, "scale_g_major", &dir);
    write(
        presets::restart_at_bar(22, 9, 2),
        &score,
        "scale_g_major_restart",
        &dir,
    );
}
