#!/usr/bin/env python3
"""Record what "unchanged" means for the 005 split of media handling out of the engine.

Run it on the code as it was before the split.
Run it with the same library path as the build (Homebrew FFmpeg on this host), because
`versions.decoder` is the libavcodec version.
It runs the release `hindsight` binary once per media fixture, with the fixture given twice,
and writes the normalised outcome of both takes to `pre_split.json`.
`crates/hindsight-io/tests/golden_split.rs` compares against that file and shares these
normalisation rules (research R14, spec SC-001, SC-007, SC-008).

    cargo build --release -p hindsight-cli
    uv run python tools/record_split_baseline.py
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCORE = ROOT / "crates/hindsight-core/tests/fixtures/scores/scale_g_major.musicxml"
MEDIA_DIRS = [
    ROOT / "crates/hindsight-core/tests/fixtures/media",
    ROOT / "crates/hindsight-io/tests/fixtures/media",
]
GOLDEN = ROOT / "crates/hindsight-io/tests/fixtures/golden/pre_split.json"
CLI = ROOT / "target/release/hindsight"

NOT_FIXTURES = {"README.md", "make_fixtures.sh"}
TMP_DIR = re.compile(r"/tmp/hindsight-[A-Za-z0-9]+")
ID_VALUE = re.compile(r"\b(?:scr|tak|ana|rep)_[0-9a-f]{32}\b")


def scrub_text(text, media_dir):
    """Make paths and ids in a message independent of the machine and the run."""
    text = text.replace(str(media_dir), "<media>")
    text = TMP_DIR.sub("<work>", text)
    return ID_VALUE.sub("<id>", text)


def scrub_json(value, media_dir):
    """Drop ids and timestamps from a report; scrub paths and ids inside the remaining strings."""
    if isinstance(value, dict):
        return {
            k: scrub_json(v, media_dir)
            for k, v in value.items()
            if not (k == "id" or k.endswith(("_id", "_ids", "_at")))
        }
    if isinstance(value, list):
        return [scrub_json(v, media_dir) for v in value]
    if isinstance(value, str):
        return scrub_text(value, media_dir)
    return value


def error_of(err, media_dir):
    if err is None:
        return None
    return {
        "reason": err.get("reason"),
        "message": scrub_text(err.get("message", ""), media_dir),
        "detail": scrub_json(err.get("detail"), media_dir),
    }


def normalise_take(run, media_dir):
    take = run["take"]
    media = take.get("media")
    if media is not None:
        media = {k: v for k, v in media.items() if k != "stored_path"}
        media = scrub_json(media, media_dir)
    analysis = run.get("analysis")
    entry = {
        "state": take["state"],
        "media": media,
        "last_media_error": scrub_json(take.get("last_media_error"), media_dir),
        "take_error": error_of(run.get("error"), media_dir),
        "analysis": None,
        "report": scrub_json(run.get("report"), media_dir),
    }
    if analysis is not None:
        entry["analysis"] = {
            "state": analysis["state"],
            "outcome": analysis.get("outcome"),
            "outcome_reason": scrub_json(analysis.get("outcome_reason"), media_dir),
            "error": error_of(analysis.get("error"), media_dir),
            "result_digest": analysis.get("result_digest"),
            "versions": analysis.get("versions"),
        }
    return entry


def record(fixture, media_dir):
    cmd = [
        str(CLI), "run", "--score", str(SCORE),
        "--take", str(fixture), "--take", str(fixture),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    try:
        doc = json.loads(proc.stdout)
    except json.JSONDecodeError as e:
        sys.exit(f"{fixture.name}: no JSON on stdout ({e}); stderr:\n{proc.stderr}")
    takes = [normalise_take(t, media_dir) for t in doc["takes"]]
    if len(takes) != 2:
        sys.exit(f"{fixture.name}: expected two takes, got {len(takes)}")
    first, repeat = takes
    digest = lambda t: (t["analysis"] or {}).get("result_digest")
    return {
        "exit_code": proc.returncode,
        "first": first,
        "repeat": repeat,
        # A repeat of the same file must give the same digest (SC-008).
        "repeat_same_digest": digest(first) == digest(repeat),
        "run_error": scrub_json(doc.get("error"), media_dir),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=GOLDEN)
    args = parser.parse_args()
    if not CLI.exists():
        sys.exit(f"{CLI} is missing: cargo build --release -p hindsight-cli")
    media_dir = next((d for d in MEDIA_DIRS if d.is_dir()), None)
    if media_dir is None:
        sys.exit("no media fixture directory found")
    fixtures = sorted(p for p in media_dir.iterdir() if p.name not in NOT_FIXTURES)
    golden = {f.name: record(f, media_dir) for f in fixtures}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(golden, indent=2, sort_keys=True) + "\n")
    print(f"wrote {len(golden)} fixtures to {args.out}")


if __name__ == "__main__":
    main()
