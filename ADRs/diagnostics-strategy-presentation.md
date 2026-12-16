---
status: "accepted"
date: 2026-12-15
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Present cover strategy clearly in Diagnostics (no resolution-order change)

Accepted 2026-12-15 — Craig Randall accepted presenting `ExtractionReport.strategy` more clearly in the configuration GUI Diagnostics view, without changing cover-resolution priority or the Strict default for `FallbackPolicy`.

## Context and Problem Statement

Wrong-cover risk is the highest user-impact product concern after verification close-out. The cover pipeline already records a stable strategy identifier on every attempt (`ExtractionReport.strategy`), and the shell can log it when `LoggingEnabled` is set. The default cover policy is already Strict (`FallbackPolicy` / `CoverPolicy::Strict`): first-image fallback is opt-in and does not run by surprise.

The remaining gap is **visibility**, not selection policy. When logging is enabled, strategy appears inside a dense detail string. The Diagnostics tab shows that string as a single column, so users who see an unexpected thumbnail cannot quickly answer “which strategy produced this?” without parsing the line by hand. Changing cover order or enabling first-image by default would address a different problem and would alter Explorer-visible behavior without new EPUB evidence.

The decision is how to make the existing strategy identifier easier to see, while keeping resolution order and Strict as the default.

## Decision Drivers

- Prefer visibility of existing diagnostics over new cover heuristics.
- Keep `FallbackPolicy` default Strict (no surprise first-image covers).
- Preserve stable strategy identifier strings used in logs and analysis tools.
- Avoid enabling file logging by default (disk use and privacy).
- Keep the shell extension path minimal; prefer GUI presentation changes.
- Do not add cover heuristics without reproducible EPUBs.

## Considered Options

- Present strategy clearly in Diagnostics (parse existing log detail; human labels) and clarify Settings copy for Strict vs First-image; leave log format compatible and optionally put `strategy=` first in the detail field.
- Enable diagnostics logging by default so strategy is always recorded.
- Change cover resolution or make first-image the default to reduce wrong-cover incidence.

## Decision Outcome

**Chosen option: present strategy clearly in Diagnostics and clarify Settings labels; do not change resolution order or the Strict default.**

Concrete posture:

1. **Policy unchanged.** Default remains Strict. First-image remains opt-in via `FallbackPolicy` / registry `FallbackPolicy=1`.
2. **Diagnostics presentation.** Parse `strategy=<id>` from the existing tab-delimited detail field. Show a dedicated Strategy column (or equivalent) using the stable id plus a short human label aligned with `docs/ARCHITECTURE.md` and `ADRs/cover-resolution-priority.md`.
3. **Settings copy.** Labels and tooltips state that Strict never uses first-image, and that First-image can select non-cover art.
4. **Logging.** File logging stays off by default. When logging is on, prefer `strategy=` early in the detail string so DebugView and the log remain scannable. Do not require a log-format version bump if parsers already scan for `strategy=`.

### Consequences

- Good, because users can identify which strategy produced a thumbnail without learning the full detail grammar.
- Good, because Strict remains the default, matching the accepted cover-resolution ADR.
- Good, because no new cover heuristics are introduced without fixtures.
- Bad, because strategy remains invisible until logging is enabled; this decision does not force always-on logging.
- Bad, because human labels can drift from identifier strings if not kept next to the architecture table.
- Bad, because IStream-based extraction still logs `<stream>` as the file name, so strategy (not path) carries most of the diagnostic value.

### Confirmation

**Implementation targets:**

- `crates/thumbsup-config/src/diag.rs` — extract strategy id from detail; label helper; unit tests for parse cases.
- `crates/thumbsup-config/src/app.rs` — Strategy column in Diagnostics; Settings tooltips/labels for fallback policy.
- `crates/thumbsup-config/src/settings.rs` — radio labels that state Strict vs first-image risk clearly.
- Optional: `crates/thumbsup-shell/src/com.rs` — order detail fields so `strategy=` appears first (still behind `LoggingEnabled`).

**Automated evidence:** unit tests in `diag.rs` for strategy extraction from representative log lines (success and failure forms).

**Manual check:** with logging enabled, extract one EPUB under Strict and confirm Diagnostics shows the expected strategy id and label.

**Out of scope for this decision:** corpus strategy histograms, always-on logging, cover priority changes, cache-after-change UX.

## Pros and Cons of the Options

### Present strategy in Diagnostics + clarify Settings (chosen)

- Good, because it uses data the pipeline already produces.
- Good, because it does not change Explorer thumbnail selection.
- Good, because it is reviewable as a small GUI/docs change (no version bump required under docs/UI-only policy).
- Bad, because users must still enable logging to populate the view.

### Enable logging by default

- Good, because strategy would always be recorded for later inspection.
- Bad, because it writes a file on every thumbnail attempt by default (disk growth, path under LOCALAPPDATA, privacy sensitivity).
- Bad, because it is a broader product change than visibility of an already-logged field.

### Change resolution order or default to first-image

- Good, because it might increase cover hit rate on poorly marked EPUBs.
- Bad, because first-image increases wrong-cover risk and contradicts the accepted Strict default.
- Bad, because priority changes alter strategy identifiers and thumbnails for existing libraries without new reproducible evidence.

## More Information

- Cover order and strategy ids: `ADRs/cover-resolution-priority.md`, `docs/ARCHITECTURE.md`
- Shell logging: `crates/thumbsup-shell/src/logging.rs`, `com.rs`
- Product focus: wrong-cover visibility before cache-after-change; no new heuristics without fixtures
