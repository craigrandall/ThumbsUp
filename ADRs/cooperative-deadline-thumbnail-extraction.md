---
status: "accepted"
date: 2026-12-12
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Use a cooperative wall-clock deadline for thumbnail extraction

Accepted 2026-12-12 — Craig Randall accepted the cooperative wall-clock deadline as the product baseline (behavior already shipped; unlimited path corrected in v0.1.4).

## Context and Problem Statement

`IThumbnailProvider` is invoked synchronously inside Explorer’s COM surrogate. A single slow extraction can make folder navigation feel laggy and, in pathological cases, contribute to the surrogate terminating the provider process. ThumbsUp’s core extraction pipeline therefore needs a policy for how (or whether) to bound wall-clock work when the shell extension is the caller.

The decision is whether to:

- enforce a cooperative wall-clock deadline checked at stage boundaries,
- run each extraction on a worker thread with a hard timeout, or
- rely on Explorer’s own process-level timeout and leave the pipeline unbounded.

This ADR evaluates those alternatives now. It does not claim that the alternatives were formally compared when the current implementation was written.

## Decision Drivers

- Keep the shell extension responsive when handed a pathological or unusually expensive EPUB.
- Prefer a failure mode that returns a typed error (`EpubError::DeadlineExceeded`) rather than an abrupt process kill when possible.
- Avoid the complexity and overhead of a worker thread per thumbnail for the common case.
- Keep tests and offline tools free of artificial time limits unless they opt in.
- Preserve stable diagnostic strategy strings so deadline aborts remain observable in the configuration GUI’s diagnostics view.

## Considered Options

- Cooperative wall-clock deadline checked at stage boundaries (current design).
- Worker thread per extraction with a hard timeout.
- No in-process deadline; rely on Explorer’s surrogate timeout only.

## Decision Outcome

**Chosen option: keep the cooperative wall-clock deadline.**

Current behavior:

- `Deadline` is a small value type holding a start time and an optional budget.
- `None` means unlimited (used by the simple entry points and by tests that must not depend on wall-clock limits).
- Production callers that want a bound use `extract_cover_with_deadline` / `extract_cover_bytes_with_deadline` and pass `Some(Duration)`.
- Checks run at strategic stage boundaries (pre-ZIP, post-container, post-OPF read, post-OPF parse, post-cover-read, post-decode). When the budget is exceeded the next checkpoint returns `EpubError::DeadlineExceeded` with elapsed and limit milliseconds.
- The mechanism is cooperative: a single long-running stage that does not check can still overshoot the budget until the next checkpoint.

No claim is made about the original implementation decision-maker’s historical deliberations. The alternatives above are evaluated as part of this ADR review.

### Consequences

- Good, because a slow EPUB can fail with a typed, diagnosable error instead of only relying on an external process kill.
- Good, because the unlimited path remains available for tests and offline tools.
- Good, because the design stays single-threaded and avoids worker-thread overhead for the common case.
- Bad, because checkpoints are discrete: work between checkpoints can still exceed the budget before the next check.
- Bad, because the production budget value is chosen by the shell extension (or its configuration); this ADR does not fix a specific duration.
- Bad, because cooperative checks do not interrupt blocking I/O or pure compute that lacks a checkpoint.

### Confirmation

**Implementation:** present in `crates/thumbsup-core/src/cover.rs` (`Deadline`, `extract_cover_with_deadline`, `extract_cover_bytes_with_deadline`, and checkpoint sites). Shell config reads `MaxThumbnailMs` from `HKCU\Software\ThumbsUp` (default 5000; `0` means unlimited).

**Automated evidence today:**
- Unit tests cover unlimited vs budgeted construction and that unlimited checks never fail.
- v0.1.4 fixed the hidden 24-hour path so `None` / unlimited is a real no-deadline path (see CHANGELOG).

**Still useful verification (not blocking acceptance of the decision):**
- End-to-end timing under a production budget against slow fixtures.
- Measurement of whether the shipping default (5000 ms) is effective on a pathological corpus.

Record measurement notes under `docs/verification/` when available.

## Pros and Cons of the Options

### Cooperative wall-clock deadline (chosen)

- Good, because it bounds wall-clock work with low overhead and a typed error.
- Good, because unlimited remains an explicit, documented mode.
- Bad, because it cannot preempt a long stage that never checks.
- Bad, because the effectiveness of any given budget has not been measured against a representative pathological corpus in this ADR.

### Worker thread per extraction with a hard timeout

- Good, because a hard timeout can be enforced even if a stage does not cooperate.
- Bad, because it adds thread creation, synchronization, and cancellation complexity on a hot path that already runs under COM.
- Bad, because cancellation of in-flight archive or decode work is not free and can leave intermediate state harder to reason about.

### No in-process deadline (rely on Explorer only)

- Good, because the core stays simpler and never fails for time reasons.
- Bad, because Explorer’s response to a slow provider is less controlled (lag, then possibly process termination) and less diagnosable from ThumbsUp’s own report.

## Evidence

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| `crates/thumbsup-core/src/cover.rs` | Current cooperative design, checkpoint sites, unlimited mode, and `DeadlineExceeded` reporting | Why the design was originally chosen, or the production budget value |
| Public API docs on `extract_cover` / `extract_cover_with_deadline` | Production callers are steered toward the deadline variant | Measured latency distributions under real Explorer load |
| `deadline_tests` module | Unlimited construction and check behavior are covered | End-to-end pipeline timing under budget |
| General COM / `IThumbnailProvider` model | Providers run in Explorer’s process/surrogate and can affect shell responsiveness | A specific Microsoft-documented timeout value that ThumbsUp must match |
| Icaros issue tracker (including #196 and #106) | Real-world reports exist of Explorer lag or thumbnail-related disruption when handling certain inputs | That those specific issues document or recommend a cooperative-deadline design for EPUB thumbnail providers |

The Icaros issues cited in the prior source comment are relevant only as general background that slow or problematic inputs can make Explorer feel bad. Current public #196 concerns PCM/audio and fragmented media behavior; #106 concerns cache visibility/behavior. Neither is treated here as primary design authority for ThumbsUp’s deadline policy.

## More Information

- Implementation: `crates/thumbsup-core/src/cover.rs`
- Error type: `EpubError::DeadlineExceeded`
- Related deferred topics (not in scope of this ADR): archive entry/byte limits and ZIP filename encoding fallback
