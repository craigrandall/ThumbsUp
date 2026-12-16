# Project status

Companion to the [roadmap](ROADMAP.md) and [CHANGELOG](../CHANGELOG.md).
This page states what is **shipped in the current tree**, what is
**implemented but not fully scenario-verified**, and what remains
**deliberately open**. It is not a release announcement.

Current product version: **0.1.4** (see workspace `Cargo.toml` and
`installer/Product.wxs`).

## Shipped product capabilities

- EPUB cover thumbnails in Windows Explorer via `IThumbnailProvider`.
- Cover candidate order documented in [ARCHITECTURE](ARCHITECTURE.md) and
  accepted in `ADRs/cover-resolution-priority.md`.
- Cooperative per-thumbnail deadline (`MaxThumbnailMs`; `0` means unlimited).
- Archive defenses: outer size cap, 50_000 entry cap, 64 MiB inner member
  cap with `take()` guard.
- Two-tier ZIP filename lookup (decoded name, then raw UTF-8 bytes).
- Configuration GUI writing `HKCU\Software\ThumbsUp`.
- Ownership-aware shell registration (per-user and machine) and MSI path
  that defers COM registration to the DLL (v0.1.3+).
- Batch tools: `thumbsup-extract`, `thumbsup-analyze`.
- Image decode whitelist: JPEG, PNG, GIF.
- Diagnostics strategy presentation: GUI parses `strategy=` and shows a
  Strategy column; Settings labels stress Strict as the default against
  surprise first-image covers (`ADRs/diagnostics-strategy-presentation.md`).
  Logging remains off by default.

## Implemented; fuller verification still useful

These decisions are accepted and the code is present. Evidence beyond unit
tests or a single integration fixture is optional follow-up, recorded under
[verification](verification/README.md):

| Area | ADR | Gap |
|------|-----|-----|
| Cover strategy frequencies | `cover-resolution-priority` | Optional private-corpus histogram; integration tests already cover main branches |

Archive entry-count and inner-size refusal evidence is recorded in
`docs/verification/archive-limits-fixtures.md` (AL-01–AL-03 all PASS).

Registry lifecycle matrix evidence is recorded in
`docs/verification/registry-ownership-matrix.md` (all PU-01–PU-07 scenarios PASS).

Cooperative deadline budget evidence is recorded in
`docs/verification/deadline-budgets.md` (DL-01–DL-03 all PASS).

ZIP encoding fallback has an integration test (v0.1.4 / Icaros #212 class);
additional real-world samples remain optional.

**Pass A (wrong-cover risk):** default `FallbackPolicy` is Strict (no surprise
first-image). Strategy visibility is a Diagnostics/Settings presentation
change only; cover resolution order is unchanged. No release tag for this
docs/UI work (still v0.1.4).

## Explicitly out of scope (see roadmap)

- General EPUB reader, converter, or full renderer.
- Broad extra image codecs without demonstrated need.
- Cross-platform Explorer replacement or general thumbnail framework.

## Documentation hygiene

- Decision records: [`ADRs/`](../ADRs/).
- Cheap honesty checks: `uv run scripts/docs_check.py` (links, version
  mentioned in CHANGELOG, no placeholder repository URL).
