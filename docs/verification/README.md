# Verification records

This directory holds **evidence** that is not itself an Architecture
Decision Record: command transcripts, scenario matrices, corpus notes,
and measurement results.

## Rules

1. **ADRs decide.** They explain why a choice was made.
2. **Confirmation points here** when evidence is more than a short
   in-ADR paragraph (large tables, repeated Windows install runs, etc.).
3. **Do not claim runs you did not perform.** Counts and outcomes are
   facts only when recorded from an actual run.
4. **Prefer content-free notes** when sharing logs (strategy identifiers
   and pass/fail are enough).

## Recorded evidence

| File | What it captures |
|------|------------------|
| `registry-ownership-matrix.md` | HKCU install / repair / uninstall / external-change scenarios (all PASS) |
| `archive-limits-fixtures.md` | Pathological ZIP/EPUB fixtures for entry-count and inner-size refusal (all PASS) |

## Still useful (optional)

| Suggested file | What to capture |
|----------------|-----------------|
| `cover-strategy-corpus.md` | Optional private-corpus strategy-identifier histogram |

Until a file exists, the corresponding Confirmation section simply states
that the evidence is not yet recorded.
