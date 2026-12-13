#!/usr/bin/env python3
"""Ratcheting comment-line check for crates/**/*.rs.

Counts full-line comments (//, ///, //!, and /* ... */ blocks) under crates/.
Fails if the count is greater than the committed baseline.

Intentional decreases are allowed (count may fall without updating the
baseline). To accept a higher count after a justified comment addition:

  uv run scripts/check-comment-ratchet.py --update-baseline
  # or: python3 scripts/check-comment-ratchet.py --update-baseline

Then commit the updated scripts/comment-baseline.txt.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
CRATES_DIR = REPO_ROOT / "crates"
BASELINE_PATH = REPO_ROOT / "scripts" / "comment-baseline.txt"


def count_comment_lines(root: Path) -> tuple[int, dict[str, int]]:
    """Return (total, per-file) counts of full-line comments under root."""
    by_file: dict[str, int] = {}
    total = 0

    for path in sorted(root.rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        count = 0
        in_block = False
        for line in text.splitlines():
            if in_block:
                count += 1
                if "*/" in line:
                    in_block = False
                continue
            stripped = line.lstrip()
            if stripped.startswith("/*"):
                count += 1
                if "*/" not in stripped[2:]:
                    in_block = True
            elif stripped.startswith("//"):
                count += 1
        rel = str(path.relative_to(root)).replace("\\", "/")
        by_file[rel] = count
        total += count

    return total, by_file


def read_baseline(path: Path) -> int:
    if not path.is_file():
        raise SystemExit(
            f"Missing baseline file: {path}\n"
            "Create it with: uv run scripts/check-comment-ratchet.py --update-baseline"
        )
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.split("#", 1)[0].strip()
        if line:
            return int(line)
    raise SystemExit(f"No integer baseline found in {path}")


def write_baseline(path: Path, value: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        f"# Maximum allowed full-line comment count under crates/**/*.rs\n"
        f"# Update intentionally with:\n"
        f"#   uv run scripts/check-comment-ratchet.py --update-baseline\n"
        f"{value}\n",
        encoding="utf-8",
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--update-baseline",
        action="store_true",
        help="Write the current count to scripts/comment-baseline.txt",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="Print per-file counts (descending)",
    )
    args = parser.parse_args()

    if not CRATES_DIR.is_dir():
        print(f"error: expected crates directory at {CRATES_DIR}", file=sys.stderr)
        return 2

    total, by_file = count_comment_lines(CRATES_DIR)

    if args.verbose:
        for rel, n in sorted(by_file.items(), key=lambda kv: (-kv[1], kv[0])):
            if n:
                print(f"{n:5d}  {rel}")
        print()

    if args.update_baseline:
        write_baseline(BASELINE_PATH, total)
        print(f"Updated baseline to {total} -> {BASELINE_PATH.relative_to(REPO_ROOT)}")
        return 0

    baseline = read_baseline(BASELINE_PATH)
    print(f"comment lines: {total}  baseline: {baseline}")

    if total > baseline:
        print(
            f"error: comment line count increased ({total} > {baseline}).\n"
            "Remove new comments, or if the increase is intentional:\n"
            "  uv run scripts/check-comment-ratchet.py --update-baseline\n"
            "and commit scripts/comment-baseline.txt.",
            file=sys.stderr,
        )
        return 1

    if total < baseline:
        print(
            f"note: count is below baseline ({total} < {baseline}); "
            "consider --update-baseline to tighten the ratchet."
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
