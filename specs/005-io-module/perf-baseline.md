# Performance baseline (before the split)

Recorded on the unchanged code at commit `61226ce` plus the Phase 1 documents, as research R14 and SC-006 require.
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
  The post-split test builds a `MemorySource` instead of a WAV, so its memory is only comparable for the file-based test that T037 re-homes into `hindsight-io`.
- Attach time is small and noisy (0.18 to 0.22 s), so compare medians of several runs.
- Synthesis time (about 2.7 s) is not part of the comparison.
