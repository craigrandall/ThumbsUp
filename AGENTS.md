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

```text
uv run scripts/check-comment-ratchet.py