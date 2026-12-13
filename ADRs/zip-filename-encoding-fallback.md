---
status: "accepted"
date: 2026-12-12
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Use a two-tier ZIP member lookup for filename encoding mismatches

Accepted 2026-12-12 — Craig Randall accepted the two-tier ZIP filename lookup as the product baseline (behavior already shipped; integration test added in v0.1.4).

## Context and Problem Statement

EPUB is a ZIP package. Cover extraction must locate members by path (`META-INF/container.xml`, the OPF, the cover image, sometimes an XHTML wrapper). The `zip` crate’s `ZipArchive::by_name` looks up members by a *decoded* name: UTF-8 when the ZIP general-purpose bit 11 (“language encoding”) flag is set, otherwise CP437. Some authoring tools write UTF-8 path bytes without setting bit 11. In that case `by_name` with a UTF-8 query string can miss a member whose on-disk central-directory bytes are exactly those UTF-8 bytes.

The decision is whether to:

- accept a fast `by_name` miss as final failure,
- always iterate central-directory raw bytes,
- or keep a two-tier strategy (fast decoded lookup, then raw-byte fallback on `FileNotFound` only).

This ADR evaluates those alternatives now. It does not claim that the alternatives were formally compared when the current implementation was written.

## Decision Drivers

- Prefer the common, correct path to stay O(1) via `by_name`.
- Recover covers when the archive stores UTF-8 path bytes without bit 11.
- Bound worst-case cost of any fallback (entry count is already capped elsewhere).
- Avoid changing the `zip` crate or re-encoding every name on every lookup.
- Keep failure mode explicit (`CoverFileMissing`) when neither path finds the member.

## Considered Options

- Two-tier lookup: `by_name` first, then raw `name_raw()` scan on `FileNotFound` only (current design).
- Fast path only: rely solely on `by_name` / decoded names.
- Always scan raw central-directory names (no decoded fast path).

## Decision Outcome

**Chosen option: keep the two-tier lookup.**

Current behavior in `read_archive_file`:

1. **Fast path:** `archive.by_name(name)`. On success, read the member (subject to the inner-size limits documented in `ADRs/archive-resource-limits.md`). On errors other than `FileNotFound`, propagate. On `FileNotFound`, continue.
2. **Slow path:** iterate `0..archive.len()`, compare each entry’s `name_raw()` bytes to `name.as_bytes()`, and read the first match. If none match, return `EpubError::CoverFileMissing`.

The slow path is O(n) in central-directory length. It runs only after a fast-path miss. Entry count is already bounded by `MAX_ARCHIVE_ENTRIES` (see the resource-limits ADR).

No claim is made about the original implementation decision-maker’s historical deliberations. The alternatives above are evaluated as part of this ADR review.

### Consequences

- Good, because well-formed archives (bit 11 set correctly, or CP437-compatible ASCII paths) stay on the fast path.
- Good, because UTF-8 path bytes without bit 11 can still resolve when the query string’s UTF-8 bytes match the central-directory bytes.
- Good, because the slow path is gated and bounded by the existing entry-count cap.
- Bad, because a pure fast-path miss still pays a full central-directory scan before failing.
- Bad, because raw-byte equality does not fix every encoding mismatch (e.g. true CP437 or local code-page names that are not UTF-8 byte-identical to the query).
- Bad, because the prevalence of the bit-11 omission case in real EPUB corpora has not been measured in this ADR.

### Confirmation

**Implementation:** present in `crates/thumbsup-core/src/cover.rs` (`read_archive_file`: `by_name` fast path, then raw-byte scan fallback).

**Automated evidence today:**
- v0.1.4 integration coverage for the Icaros #212 class: UTF-8 ZIP name without the language-encoding flag; asserts the fast path misses while extraction still succeeds via the raw-name fallback (see CHANGELOG).

**Still useful verification (optional):**
- Additional real-world EPUB samples that depend on the slow path, noted under `docs/verification/`.

Related: `ADRs/archive-resource-limits.md` (entry-count bound on slow-path scan cost).

## Pros and Cons of the Options

### Two-tier lookup (chosen)

- Good, because it preserves fast-path performance for the majority case.
- Good, because it recovers a documented class of mis-flagged UTF-8 names without changing the ZIP library.
- Bad, because miss paths become more expensive, and not every encoding mismatch is recoverable by raw UTF-8 equality.

### Fast path only

- Good, because the code stays smaller and every lookup is O(1) hash behavior from the crate.
- Bad, because members stored as UTF-8 without bit 11 can be reported missing even when the bytes are present.

### Always scan raw names

- Good, because behavior does not depend on the crate’s decoding rules or bit 11.
- Bad, because every lookup becomes O(n), including the common well-formed case.
- Bad, because it still only matches exact byte equality against the query’s UTF-8 encoding.

## Evidence

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| `crates/thumbsup-core/src/cover.rs` (`read_archive_file`) | Current two-tier algorithm and its cost notes | Prevalence of bit-11 omissions in EPUB libraries |
| `zip` crate name decoding rules (bit 11 → UTF-8, else CP437) | Why a UTF-8 query can miss UTF-8 bytes stored without the flag | That every authoring tool behaves this way |
| [Icaros issue #212](https://github.com/Xanashi/Icaros/issues/212) | Real-world ZIP/CBZ thumbnail failures involving non-ASCII / encoding-sensitive archive filenames; discussion of UTF-8 forcing (e.g. 7-Zip `cu`) and locale effects; fixed on the Icaros side in 3.3.6 with different handling | That #212 is an EPUB-specific reproduction of ThumbsUp’s exact bit-11 omission scenario, or that Icaros adopted the same two-tier algorithm |
| `ADRs/archive-resource-limits.md` | Entry-count cap bounds any slow-path scan | Encoding policy itself |

Icaros #212 is treated as evidence that ZIP filename encoding mismatches are a practical thumbnail-provider problem class. It is not treated as primary design authority for ThumbsUp’s two-tier algorithm or as proof of the specific “UTF-8 without bit 11” EPUB authoring pattern described in the prior source comment.

## More Information

- Implementation: `crates/thumbsup-core/src/cover.rs` (`read_archive_file`)
- Related: `ADRs/archive-resource-limits.md` (entry-count and inner-size bounds that also constrain the slow path)
- ZIP general-purpose bit 11: language encoding flag (UTF-8 when set)
