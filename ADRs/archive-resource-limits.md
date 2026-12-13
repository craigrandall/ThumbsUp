---
status: "accepted"
date: 2026-12-12
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Bound archive entry count and inner-file size during cover extraction

Accepted 2026-12-12 — Craig Randall accepted the hard archive resource caps and `take()` read guard as the product baseline (behavior already shipped).

## Context and Problem Statement

Cover extraction opens the EPUB as a ZIP archive, indexes its central directory, and reads selected members (container, OPF, cover image, sometimes an XHTML wrapper). Pathological archives can contain tens of thousands of entries or declare/expand to extremely large member sizes. In a thumbnail provider that runs inside Explorer’s process/surrogate, unbounded work or allocation can lag the shell or contribute to instability.

The decision is how aggressively to bound:

- the number of central-directory entries accepted,
- the size of any single member read into memory,
- and whether a declared size alone is trusted when reading.

This ADR evaluates those bounds now. It does not claim that the specific constants were formally derived from a measured corpus when they were first chosen.

## Decision Drivers

- Keep Explorer responsive when handed pathological EPUBs.
- Prefer early, typed refusal (`EpubError::TooLarge`) over unbounded allocation or long central-directory work.
- Preserve headroom for legitimate large covers (e.g. high-resolution JPEGs).
- Keep the limits simple and visible in one place in the core extraction path.
- Avoid relying solely on the outer `size_limit` argument, which bounds the whole EPUB bytes, not inner expansion or entry count.

## Considered Options

- Hard caps on entry count and inner-file bytes, with a `take()` guard against fraudulent declared sizes (current design).
- Rely only on the caller-supplied outer `size_limit` and the ZIP crate’s defaults.
- Soft limits with progressive degradation (e.g. skip non-cover members) instead of hard refusal.

## Decision Outcome

**Chosen option: keep the hard caps and the `take()` read guard.**

Current behavior:

1. **`MAX_ARCHIVE_ENTRIES` (50_000)** — After `ZipArchive::new`, if `archive.len()` exceeds the cap, extraction fails with `EpubError::TooLarge` and strategy `"too-many-entries"`. Legitimate EPUBs are typically a few hundred entries; 50k is large headroom relative to that, while still rejecting archives in the multi-thousand to tens-of-thousands range that have caused shell problems in related tools.
2. **`MAX_INNER_FILE_BYTES` (64 MiB)** — Before reading a member, if the declared uncompressed size exceeds the cap, refuse. After reading, if the actual bytes exceed the cap, refuse. 64 MiB is intended to accommodate large legitimate cover JPEGs while still bounding memory.
3. **`take(MAX_INNER_FILE_BYTES + 1)`** — The read path does not trust a low declared size alone. A fraudulent compressed-size or similar mismatch cannot force an unbounded `read_to_end`.

These limits are independent of the cooperative deadline and of the caller’s outer `size_limit` on the whole EPUB buffer.

No claim is made about the original implementation decision-maker’s historical deliberations. The alternatives above are evaluated as part of this ADR review.

### Consequences

- Good, because pathological entry counts and oversized members fail early with a typed error instead of unbounded work inside the shell process.
- Good, because the outer EPUB size limit and the inner limits address different failure modes.
- Good, because the `take()` guard closes a declared-size lie that a simple pre-check would miss.
- Bad, because a legitimate archive above the entry cap or a legitimate cover above 64 MiB will be refused.
- Bad, because the specific constants (50k, 64 MiB) have not been re-derived from a measured ThumbsUp corpus in this ADR; they are retained as the existing policy with external motivation for the entry-count concern.
- Bad, because central-directory allocation still occurs up to the cap before refusal.

### Confirmation

**Implementation:** present in `crates/thumbsup-core/src/cover.rs` (`MAX_INNER_FILE_BYTES = 64 MiB`, `MAX_ARCHIVE_ENTRIES = 50_000`, post-open entry-count check, and `read_zip_file` / `take()` guard). Outer size limit remains configurable (default 256 MiB).

**Automated evidence today:**
- Dedicated pathological fixtures for entry-count refusal and inner-size refusal are **not** claimed as present. Unit coverage in this area is thinner than for deadlines.

**Still useful verification (recommended follow-up, not blocking acceptance of the decision):**
- Fixtures with >50_000 central-directory entries.
- Members with fraudulent or oversized uncompressed sizes exercised through the extraction pipeline.
- Record results under `docs/verification/`.

Related: cooperative deadline — `ADRs/cooperative-deadline-thumbnail-extraction.md`.

## Pros and Cons of the Options

### Hard caps + `take()` guard (chosen)

- Good, because refusal is explicit, cheap to check, and diagnosable.
- Good, because it does not depend on the ZIP crate rejecting the archive on its own.
- Bad, because fixed constants can refuse rare legitimate inputs or still allow costly work below the cap.

### Rely only on outer `size_limit` and ZIP defaults

- Good, because the core would carry fewer magic numbers.
- Bad, because a small outer EPUB can still contain a huge expanded member or a huge central directory.
- Bad, because Explorer impact from high entry counts is a documented class of failure in related EPUB thumbnail tools.

### Soft limits / progressive degradation

- Good, because some partial progress might still produce a thumbnail.
- Bad, because partial progress on a pathological archive is harder to reason about and may still spend unacceptable time or memory before giving up.
- Bad, because strategy and error reporting become more complex for little guaranteed user benefit in the shell path.

## Evidence

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| `crates/thumbsup-core/src/cover.rs` | Current constants, check sites, and `take()` guard | That 50k / 64 MiB are optimal for every library |
| [DarkThumbs issue #5](https://github.com/L0garithmic/DarkThumbs/issues/5) (also referenced as fire-eggs/DarkThumbs) | Real-world reports of Explorer instability on EPUBs with very large internal file counts (examples cited in the issue in the 5,000–10,000+ range). Investigation pointed at parser/stack behavior under high entry counts | That ThumbsUp’s streaming path has the same stack-overflow bug, or that 50k is the minimal safe threshold |
| Outer `size_limit` API on extract entry points | Callers can bound whole-EPUB bytes | That outer size alone bounds inner expansion or entry count |

DarkThumbs #5 is used as motivation that high entry counts are a practical Explorer risk class. ThumbsUp’s mitigation is different (hard cap after open, streaming parsers) and is not presented as a port of DarkThumbs’ fix.

## More Information

- Implementation: `crates/thumbsup-core/src/cover.rs`
- Related deferred topic (not in scope): ZIP filename encoding fallback (`by_name` / `name_raw` two-tier lookup)
- Related: cooperative deadline — `ADRs/cooperative-deadline-thumbnail-extraction.md`
