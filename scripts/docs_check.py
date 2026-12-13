#!/usr/bin/env python3
"""Cheap documentation honesty checks for ThumbsUp (stdlib only).

Usage (from repo root):
  uv run scripts/docs_check.py
  python3 scripts/docs_check.py

Exit code 1 if any FAIL is reported. WARN never fails the run.

Checks:
  D1  Cargo.toml repository is not the example.com placeholder          FAIL
  D2  workspace version appears in CHANGELOG.md                            FAIL
  D3  relative Markdown links in README.md, docs/, ADRs/ resolve           FAIL
  D4  ADR status vs body language drift                                    WARN
  D5  README structure fence does not claim thumbsup-shell/ is root        FAIL
"""
from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
results: list[tuple[str, str, str]] = []


def add(level: str, where: str, msg: str) -> None:
    results.append((level, where, msg))


def read(p: pathlib.Path) -> str:
    return p.read_text(encoding="utf-8")


cargo = read(ROOT / "Cargo.toml")
if "github.com/example/thumbsup" in cargo:
    add("FAIL", "Cargo.toml", "repository still points at example placeholder")
elif "github.com/craigrandall/ThumbsUp" not in cargo:
    add("WARN", "Cargo.toml", "repository does not name craigrandall/ThumbsUp")

m = re.search(r'^version\s*=\s*"([0-9.]+)"', cargo, re.M)
if not m:
    add("FAIL", "Cargo.toml", "could not find workspace version")
else:
    ver = m.group(1)
    cl = read(ROOT / "CHANGELOG.md")
    if ver not in cl and f"v{ver}" not in cl:
        add("FAIL", "CHANGELOG.md", f"workspace version {ver} not mentioned")

link_re = re.compile(r"\[([^\]]*)\]\(([^)]+)\)")
md_files: list[pathlib.Path] = [ROOT / "README.md"]
for sub in ("docs", "ADRs"):
    d = ROOT / sub
    if d.is_dir():
        md_files.extend(sorted(d.rglob("*.md")))

for md in md_files:
    if not md.is_file():
        continue
    text = read(md)
    text_nofence = re.sub(r"(?ms)^```.*?^```", "", text)
    for match in link_re.finditer(text_nofence):
        target = match.group(2).strip()
        if target.startswith(("http://", "https://", "mailto:", "#")):
            continue
        path_part = target.split("#", 1)[0]
        if not path_part:
            continue
        resolved = (md.parent / path_part).resolve()
        try:
            resolved.relative_to(ROOT.resolve())
        except ValueError:
            add("WARN", str(md.relative_to(ROOT)), f"link escapes repo: {target}")
            continue
        if not resolved.exists():
            add("FAIL", str(md.relative_to(ROOT)), f"broken relative link: {target}")

for adr in sorted((ROOT / "ADRs").glob("*.md")):
    if adr.name in {"_README.md", "adr-template.md"}:
        continue
    text = read(adr)
    st = re.search(r'status:\s*"([^"]+)"', text)
    if not st:
        add("WARN", str(adr.relative_to(ROOT)), "missing status front matter")
        continue
    status = st.group(1)
    if status == "proposed" and "**Chosen option:" in text:
        add(
            "WARN",
            str(adr.relative_to(ROOT)),
            "status is proposed but Decision Outcome says Chosen option",
        )
    if status == "accepted" and "This proposal is not accepted" in text:
        add(
            "WARN",
            str(adr.relative_to(ROOT)),
            "status is accepted but body still says proposal is not accepted",
        )
    if "not considered implemented or verified yet" in text and status == "accepted":
        # registry-style stale confirmation
        if "Implementation:** present" not in text and "Implementation: present" not in text:
            add(
                "WARN",
                str(adr.relative_to(ROOT)),
                "accepted ADR still claims not implemented/verified",
            )

readme = read(ROOT / "README.md")
if re.search(r"```\s*\nthumbsup-shell/\s*\n├── Cargo\.toml", readme):
    add(
        "FAIL",
        "README.md",
        "structure diagram still presents thumbsup-shell/ as workspace root",
    )

fails = 0
for level, where, msg in results:
    print(f"{level}: {where}: {msg}")
    if level == "FAIL":
        fails += 1
if not results:
    print("OK: no documentation check findings")
sys.exit(1 if fails else 0)
