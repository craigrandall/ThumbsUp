---
name: delete-comment
description: Classify and remove or relocate Rust comments in ThumbsUp under the project comment policy. Use when asked to delete comments, audit comments, run a comment cleanup pass, enforce the comment ratchet, or invoke /delete-comment.
---

# Delete-comment (ThumbsUp)

Repeatable comment hygiene for this repository only. Prefer small, reviewable
PRs. Never mix mass comment deletion with behavior changes.

## Classification

For each full-line comment (`//`, `///`, `//!`, block comments), assign exactly one class.

| Class | Meaning |
|-------|---------|
| **Tautology** | Restates names, types, or the next line of code with no extra information |
| **Stale** | Refers to removed code, wrong behavior, or outdated paths |
| **Excuse** | Rationalizes a known weakness (silent failure, false docs, unproven test, sentinel API) instead of fixing it |
| **Decision Record** | Non-obvious *why* — trade-offs, security, shell/COM contracts, priority order, deliberate non-compliance |

When unsure between Tautology and Decision Record, keep it and treat as Decision Record only if removing it would lose a real constraint or alternative.

## Actions

### Tautology or Stale

- Delete the comment.
- Do not change code behavior in the same PR unless a Stale comment proved the code is wrong — then fix in a **separate** PR.

### Excuse

1. **Do not** only delete the comment and leave the weakness.
2. File or update a GitHub Issue with evidence path, current behavior, and acceptance criteria.
3. Prefer a **fix PR** that closes the Issue.
4. Only delete the Excuse comment in the fix PR (or after the Issue exists if the comment is actively misleading).

### Decision Record

1. Do **not** delete as noise.
2. If the decision is still active and not already in `ADRs/`, add or update an ADR using `ADRs/adr-template.md` and `ADRs/_README.md` (descriptive filename, no numeric prefix).
3. Replace the in-code block with a short pointer, e.g. `// See ADRs/<name>.md`, **or** leave a one-line pointer if the ADR fully captures the why.
4. Keep `///` on public API items required by `#![deny(missing_docs)]` in `thumbsup-core` — those are API docs, not optional narration.

## Out of scope for this skill

- Clap `///` help text on CLI args (user-facing).
- GUI user-visible strings.
- License headers if any are added later.
- Changing the comment-line **ratchet** policy without explicit ask.

## Ratchet workflow

This repo ratchets full-line comments under `crates/**/*.rs`:

```text
scripts/check-comment-ratchet.py
scripts/comment-baseline.txt
```

After every comment-affecting change:

1. Run `uv run scripts/check-comment-ratchet.py`
2. If the count **decreased**, optionally tighten  
   `uv run scripts/check-comment-ratchet.py --update-baseline`
3. If the count **increased** intentionally (e.g. new API docs), update the baseline in the **same** PR and explain why in the commit message
4. CI fails only when count **exceeds** baseline

## Suggested PR shapes

| PR type | Contents |
|---------|----------|
| Cleanup | Tautology/Stale deletions only; no logic changes |
| ADR extract | Move Decision Record text to `ADRs/`, leave pointers |
| Excuse fix | Behavior/test/docs fix + delete the Excuse comment; closes Issue |

Do not combine all three in one PR.

## Working procedure

1. Scope a path or theme (e.g. `crates/thumbsup-config`, or “stale only”).
2. List candidate comments with classification (short table in the PR body).
3. Apply actions above.
4. Run the developer gate and the comment ratchet.
5. Commit with a message that states class of cleanup (e.g. `docs: remove tautological comments in …`).

## Developer gate (Windows)

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features
uv run scripts/check-comment-ratchet.py
cargo build --release
```

## References in-repo

- Ratchet — `scripts/check-comment-ratchet.py`, `scripts/comment-baseline.txt`
- ADR rules — `ADRs/_README.md`, `ADRs/adr-template.md`
- Registry ownership (example ADR) — `ADRs/registry-ownership.md`
