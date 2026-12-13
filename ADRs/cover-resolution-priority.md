---
status: "accepted"
date: 2026-12-12
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Retain the ordered EPUB cover-resolution compatibility policy

Accepted 2026-12-12 — Craig Randall accepted retention of the ordered cover-resolution compatibility policy as the product baseline (behavior already shipped).

## Context and Problem Statement

`thumbsup-core` resolves an EPUB cover from several possible declarations and conventions. The resolution order is observable outside the parser: `ExtractionReport.strategy` identifies the strategy that succeeded, and the architecture documentation describes those identifiers as stable values used in logs and the diagnostics view. The core is consumed by the Windows shell extension, the configuration application, and the extraction and analysis tools. Changing the policy can therefore change both the selected image and the strategy reported to those consumers.

The inputs are not uniform. EPUB 3 provides the `cover-image` manifest property. EPUB 2 commonly uses `<meta name="cover">` and may also contain the legacy `<guide>` element. ThumbsUp additionally recognizes conventional manifest IDs. The EPUB 3 specification treats `guide` as a legacy element retained for EPUB 2 compatibility and superseded for EPUB 3 by navigation-document landmarks.

The decision to record is whether to retain the existing ordered compatibility policy, narrow resolution to formal metadata, or expose the priority order as user configuration. This ADR evaluates those alternatives now. It does not claim that the alternatives were formally evaluated when the original implementation was written.

## Decision Drivers

- Prefer explicit cover declarations before publisher conventions and fallback heuristics.
- Preserve compatibility with EPUB 2 material that uses legacy package-document structures.
- Keep selection deterministic so the same input and policy produce the same selected strategy.
- Preserve stable `ExtractionReport.strategy` identifiers used by downstream diagnostics and analysis.
- Keep first-manifest-image selection opt-in rather than silently selecting an arbitrary image.

## Considered Options

- Retain the current ordered compatibility policy.
- Resolve only formal EPUB cover metadata and omit conventional-ID and guide fallbacks.
- Expose the strategy order as a user-configurable priority list.

## Decision Outcome

**Chosen option: retain the current ordered compatibility policy.**

The current implementation applies the following candidate-selection order:

1. **EPUB 3 manifest property:** the first manifest item whose `properties` contains the `cover-image` token (word match).
2. **EPUB 2 metadata:** the manifest item identified by `<meta name="cover" content="…">`. If the ID reference is dangling, resolution continues.
3. **Conventional manifest IDs:** an image item whose ID is `cover`, `cover-image`, `ci`, or `coverimage`.
4. **Guide thumbnail reference:** `type="thumbimagestandard"`, but only when its href has a recognized image extension.
5. **Guide cover reference:** `type="cover"`. A recognized image extension is treated as a direct image; otherwise the referenced resource is treated as a possible XHTML wrapper and scanned for its first `<img>` source.
6. **First manifest image:** considered only when `CoverPolicy::FirstImageFallback` is selected.

The first three candidates are handled by `OpfPackage::resolve_cover(CoverPolicy::Strict)`. The guide and optional first-image candidates are handled by the higher-level extraction pipeline in `cover.rs`.

This order is a candidate-selection policy, not an image-quality ranking. After a candidate path has been selected, a later archive read failure does not generally cause the pipeline to retry the next candidate.

No claim is made here about the original implementation decision-maker’s historical deliberations. The alternatives above are evaluated as part of this ADR review, not presented as a recovered historical record.

### Consequences

- Good, because formal EPUB declarations take precedence over conventions and fallbacks.
- Good, because legacy EPUB 2 guide references remain available as compatibility paths even though `guide` is legacy for EPUB 3.
- Good, because the selection order and resulting strategy identifier remain deterministic for a given input and policy.
- Bad, because an earlier candidate can be selected even when a later candidate might be a better-looking cover; the policy does not compare image quality.
- Bad, because conventional IDs and extension-based guide handling are compatibility heuristics, not guarantees that the selected resource is the intended cover.
- Bad, because a selected candidate that later fails to read can fail extraction rather than always falling through to another candidate.
- Bad, because changing the order can alter thumbnails and strategy identifiers consumed by downstream diagnostics and analysis.

### Confirmation

**Implementation:** present in `crates/thumbsup-core/src/opf.rs` (`OpfPackage::resolve_cover` for candidates 1–3) and `crates/thumbsup-core/src/cover.rs` (guide candidates 4–6, optional first-image candidate 7, and strategy classification).

**Automated evidence today:**
- Unit tests in `opf.rs` cover manifest-property precedence, dangling EPUB 2 ID references, guide-reference parsing, separation of `thumbimagestandard`, and ignoring references outside `<guide>`.
- Integration tests exercise the extraction pipeline for guide direct images, XHTML wrappers, priority vs first-image, conventional ids, EPUB 2/3 covers, and related DarkThumbs-derived cases (`crates/thumbsup-core/tests/`).

**Still useful verification (not blocking acceptance of the decision):**
- Optional corpus notes under `docs/verification/` on how often each strategy identifier appears on a private library.
- Explicit assertion that a selected candidate whose archive read fails does not silently advance to the next candidate (policy already described in this ADR).

Record additional evidence under `docs/verification/` and link it here when it exists.

## Pros and Cons of the Options

### Retain the current ordered compatibility policy

- Good, because it balances formal metadata with compatibility for older and inconsistently authored EPUBs.
- Good, because the strategy order is explicit and the existing report identifiers remain stable.
- Good, because the first-image heuristic remains opt-in.
- Bad, because the policy has more branches and heuristics to maintain.
- Bad, because ordering can prefer a technically valid but visually inferior candidate.
- Bad, because the real-world prevalence and quality of every fallback have not been measured against a representative corpus.

### Resolve only formal EPUB cover metadata

- Good, because the implementation would be smaller and rely less on publisher conventions.
- Good, because it would reduce the number of heuristics that can select an unintended image.
- Bad, because EPUBs relying on conventional IDs or legacy guide references would no longer resolve through those mechanisms.
- Bad, because it would change existing thumbnails and strategy outcomes for affected files.

### Expose a user-configurable priority list

- Good, because users could adapt resolution to unusual libraries or publishing conventions.
- Good, because differing preferences would not require changing the core implementation.
- Bad, because configuration would become another input to reproducibility and diagnostics.
- Bad, because the GUI, CLI tools, documentation, and report semantics would need a clear shared configuration contract.
- Bad, because no established user requirement for an arbitrary priority list is documented.

## Evidence

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| `crates/thumbsup-core/src/opf.rs` | Current parser, manifest-selection order, conventional IDs, and guide-reference capture | Why the original implementation was chosen |
| `crates/thumbsup-core/src/cover.rs` | Current high-level guide and fallback candidate order, and strategy classification | That every selected archive resource is present, readable, or visually correct |
| `docs/ARCHITECTURE.md` | Strategy identifiers are described as stable and used in logs/diagnostics; core is shared by multiple consumers | A historical decision record or measured compatibility benefit |
| `opf.rs` unit tests | Specific parser and manifest-resolution behaviors are tested | Complete end-to-end coverage of the six candidate paths |
| [DarkThumbs issue #9](https://github.com/fire-eggs/DarkThumbs/issues/9) and owner comments | A real-world report included EPUB 2 guide references and an XHTML cover-page example. The owner later clarified that the two reported samples had other explanations (archive-path handling; a `cover-image` manifest item) and that a separate guide-to-XHTML case remained of interest. | That the two reported samples required ThumbsUp’s guide fallback, that guide-only covers are prevalent, or that particular publishers were responsible |
| [EPUB 3.3](https://www.w3.org/TR/epub-33/) | `guide` is treated as a legacy element | How often real EPUB libraries still depend on guide references |

The DarkThumbs issue is relevant evidence that legacy guide structures occur; it is not proof that its reported samples required the guide fallback path. Publisher-specific attributions that appear in the prior source comments were not independently established in this review and are not carried forward here.

The original rationale and acceptance history for the current ThumbsUp policy have not been established from the source material reviewed for this ADR. No prevalence figures from a representative EPUB corpus are available.

## More Information

- Implementation: `crates/thumbsup-core/src/opf.rs`, `crates/thumbsup-core/src/cover.rs`
- Shared architecture and strategy identifiers: `docs/ARCHITECTURE.md`
- External compatibility example: [DarkThumbs issue #9](https://github.com/fire-eggs/DarkThumbs/issues/9)
- EPUB 3 context: [EPUB 3.3](https://www.w3.org/TR/epub-33/)
