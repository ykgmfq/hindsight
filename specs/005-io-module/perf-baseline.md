# Performance baseline (before the split)

Recorded on the unchanged code at commit `61226ce`, as SC-006 requires.
After the split the same test must stay within +10% time and +0% peak memory.

## How it was measured

```sh
export LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib LD_LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib
cargo test -p hindsight-core --release --test perf --no-run
/usr/bin/time -v <perf test binary> --ignored --nocapture perf_analysis_of_a_five_minute
```

Host: 8 cores, Linux 7.2, FFmpeg 63.24.100 from Homebrew (libavcodec).
The test is `perf_analysis_of_a_five_minute_take_within_five_minutes`: a synthetic 329.6 s take written as a WAV, attached with `attach_media`, then analysed.
The binary is run directly, because `time -v` around `cargo test` would report the compiler's memory.

## Result

Three runs, in seconds:

| Run | Attach (`attach_media`) | Analysis | Peak resident memory |
|---|---|---|---|
| 1 | 0.215 | 3.704 | 197 604 kB |
| 2 | 0.182 | 3.285 | 197 504 kB |
| 3 | 0.189 | 3.132 | 197 568 kB |
| Median | 0.189 | 3.285 | 197 568 kB |

The limits after the split, from the median: attach at most 0.208 s, analysis at most 3.61 s, peak memory at most 197 568 kB.

## Caveats for the comparison

- Peak memory covers the whole test process, including the in-memory synthesis of the performance before it is written out.
  The post-split test builds a `MemorySource` instead of a WAV, so its memory is only comparable for the file-based test in `hindsight-io`.
- Attach time is small and noisy (0.18 to 0.22 s), so compare medians of several runs.
- Synthesis time (about 2.7 s) is not part of the comparison.

## After the split (SC-006)

Measured on the same host with `crates/hindsight-io/tests/perf.rs` (`perf_attach_and_analysis_of_a_file_take`), which builds the same 329.6 s take through the engine tests' generator and attaches it as a WAV through `FileSource`.
The binary was run directly under `/usr/bin/time -v`, as for the baseline.

| Run | Attach (`attach_source`) | Analysis | Peak resident memory |
|---|---|---|---|
| 1 | 0.163 | 2.931 | 194 852 kB |
| 2 | 0.163 | 2.896 | 195 076 kB |
| 3 | 0.164 | 2.896 | 194 948 kB |
| Median | 0.163 | 2.896 | 194 948 kB |

Against the limits above, all three hold: attach 0.163 s (at most 0.208 s), analysis 2.896 s (at most 3.61 s), peak memory 194 948 kB (at most 197 568 kB).
Another build was sharing the machine during some runs, so treat the small improvement over the baseline as noise.
