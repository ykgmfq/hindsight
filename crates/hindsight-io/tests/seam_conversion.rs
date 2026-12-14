//! Every file reaches the engine in the seam format, whatever it was.
mod support;

use hindsight_io::{AudioSource, SAMPLE_RATE, SourceErrorKind, verify_stream};
use std::path::Path;
use support::*;

/// How a sample is stored in a test WAV.
#[derive(Clone, Copy, Debug)]
enum Encoding {
    Int16,
    Int24,
    Int32,
    Float32,
}

/// Write `seconds` of a 220 Hz sine, the same in every channel.
fn write_sine_wav(path: &Path, rate: u32, channels: u16, encoding: Encoding, seconds: f64) {
    let (bits, format) = match encoding {
        Encoding::Int16 => (16, hound::SampleFormat::Int),
        Encoding::Int24 => (24, hound::SampleFormat::Int),
        Encoding::Int32 => (32, hound::SampleFormat::Int),
        Encoding::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: bits,
        sample_format: format,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    let frames = (f64::from(rate) * seconds) as u32;
    for i in 0..frames {
        let x = 0.5 * (std::f64::consts::TAU * 220.0 * f64::from(i) / f64::from(rate)).sin();
        for _ in 0..channels {
            match encoding {
                Encoding::Int16 => writer.write_sample((x * 32767.0) as i16).unwrap(),
                Encoding::Int24 => writer.write_sample((x * 8_388_607.0) as i32).unwrap(),
                Encoding::Int32 => writer.write_sample((x * 2_147_483_647.0) as i32).unwrap(),
                Encoding::Float32 => writer.write_sample(x as f32).unwrap(),
            }
        }
    }
    writer.finalize().unwrap();
}

#[test]
fn other_rates_channel_counts_and_sample_types_convert_to_the_seam() {
    let dir = tempfile::tempdir().unwrap();
    for rate in [8_000, 22_050, 44_100, 48_000, 96_000] {
        for channels in [1, 2] {
            for encoding in [
                Encoding::Int16,
                Encoding::Int24,
                Encoding::Int32,
                Encoding::Float32,
            ] {
                let label = format!("{rate} Hz, {channels} ch, {encoding:?}");
                let path = dir.path().join("in.wav");
                write_sine_wav(&path, rate, channels, encoding, 1.0);

                let prepared = prepare_file(&path).unwrap_or_else(|e| panic!("{label}: {e}"));
                let mut stream = prepared
                    .source
                    .open()
                    .unwrap_or_else(|e| panic!("{label}: {e}"));
                let count = verify_stream(&mut *stream).unwrap_or_else(|e| panic!("{label}: {e}"));
                let seconds = count as f64 / f64::from(SAMPLE_RATE);
                assert!((seconds - 1.0).abs() < 0.05, "{label}: {seconds} s");

                let samples = read_all(&prepared.source).unwrap();
                let mid = &samples[samples.len() / 4..samples.len() * 3 / 4];
                let hz = zero_crossing_hz(mid);
                assert!((hz - 220.0).abs() < 3.0, "{label}: {hz} Hz");
                let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                // swresample's default downmix keeps power: two equal channels sum to 1/sqrt(2) each.
                let expected = if channels == 2 {
                    0.5 * std::f32::consts::SQRT_2
                } else {
                    0.5
                };
                assert!((peak - expected).abs() < 0.03, "{label}: peak {peak}");
            }
        }
    }
}

#[test]
fn a_format_change_in_the_middle_of_a_file_is_converted_in_every_part() {
    // Two MP3 streams glued together: 220 Hz at 44.1 kHz, then 330 Hz at 24 kHz.
    let prepared = prepare_file(&fixture_seam("rate_change.mp3")).unwrap();
    match read_all(&prepared.source) {
        Ok(samples) => {
            let n = samples.len();
            let first = &samples[n / 10..n * 3 / 10];
            let last = &samples[n * 7 / 10..n * 9 / 10];
            assert!((zero_crossing_hz(first) - 220.0).abs() < 5.0, "first part");
            assert!((zero_crossing_hz(last) - 330.0).abs() < 5.0, "last part");
        }
        // A decoder that cannot follow the change must say so, and never yield mixed content.
        Err(e) => assert_eq!(e.kind, SourceErrorKind::UndecodableMedia, "{e}"),
    }
}

/// A file under `fixtures/seam`.
fn fixture_seam(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/seam")
        .join(name)
}

#[test]
fn two_decodes_of_the_same_file_are_bit_identical() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("in.wav");
    write_sine_wav(&wav, 44_100, 2, Encoding::Int16, 2.0);
    let files = [
        wav,
        media_fixture("tone.m4a"),
        media_fixture("tone.mp3"),
        media_fixture("tone.webm"),
        fixture_seam("rate_change.mp3"),
    ];
    for path in files {
        let prepared = prepare_file(&path).unwrap();
        let bits = |s: Vec<f32>| s.into_iter().map(f32::to_bits).collect::<Vec<_>>();
        let a = bits(read_all(&prepared.source).unwrap());
        let b = bits(read_all(&prepared.source).unwrap());
        assert!(!a.is_empty());
        assert_eq!(a, b, "{}", path.display());
        // A second source over the same file decodes the same bits as well.
        let again = prepare_file(&path).unwrap();
        assert_eq!(
            a,
            bits(read_all(&again.source).unwrap()),
            "{}",
            path.display()
        );
    }
}
