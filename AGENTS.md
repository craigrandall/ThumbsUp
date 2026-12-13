# Agent notes (ThumbsUp)

Instructions for AI coding agents working in this repository.

## Skills

Project skills live under `skills/`. When a task matches a skill’s
description, read that skill’s `SKILL.md` and follow it.

| Path | Use when |
|------|----------|
| `skills/delete-comment/` | Comment audit or cleanup; classifying or removing comments; `/delete-comment`; comment-line ratchet questions |

## Comment policy (summary)

- Full-line comments under `crates/` are ratcheted by
  `scripts/check-comment-ratchet.py` (baseline:
  `scripts/comment-baseline.txt`).
- Prefer the delete-comment skill over ad-hoc mass deletion.
- Decision Records belong in `ADRs/` (see `ADRs/_README.md`).
- Do not mix comment-only cleanup with behavior changes in the same PR.
- `thumbsup-core` uses `#![deny(missing_docs)]` — public API docs are
  required, not optional narration.

## Verification

Follow `docs/CONTRIBUTING.md`. After any comment edit, run:

Prefer `uv run` locally (matches project tooling). CI may invoke `python3`
directly on the runner (no uv install required there).

```text
uv run scripts/check-comment-ratchet.py
```

After documentation edits, also run:

```text
uv run scripts/docs_check.py
```

`docs_check.py` is a cheap honesty gate (relative links, workspace version
mentioned in CHANGELOG, ADR status drift, README structure root). It does
not prove prose accuracy.

## Documentation map

- Product behavior and layout: `README.md`, `docs/ARCHITECTURE.md`
- Shipped vs verification gaps: `docs/status.md`
- Evidence that is not an ADR: `docs/verification/`
- Decision records: `ADRs/`
