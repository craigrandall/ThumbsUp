# Architecture Decision Records

This directory contains the Architecture Decision Records (ADRs) for
ThumbsUp. ADRs document consequential engineering decisions: choices that
are costly or disruptive to reverse, constrain work across components,
and have genuine alternatives worth considering.

ADRs explain **why** a decision was made. They do not replace the source
code, current architecture documentation, implementation plans, or
verification records.

## Directory contents

- `adr-template.md` — the repository's ADR template.
- `*.md` — individual decision records. Use descriptive filenames without
  numeric, date, or version prefixes.

The current architecture and component boundaries are described in
[`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md).

## When to write an ADR

Write an ADR when a decision:

1. Is expensive or disruptive to reverse.
2. Constrains later work across components or system boundaries.
3. Has two or more reasonable alternatives with meaningful trade-offs.

Do not use ADRs for routine implementation details, temporary tasks,
bug reports, or decisions that are already adequately captured by a
more appropriate project document.

## Required content

Every new ADR must contain:

- The five metadata fields in the template.
- Context and Problem Statement.
- Considered Options, including at least two genuine alternatives.
- Decision Outcome.
- Decision Drivers.
- Consequences.
- Confirmation.
- Pros and Cons of the Options.

Keep the alternatives honest. Record meaningful disadvantages of the
chosen option as well as the advantages. Do not reconstruct rationale
that was never established.

## Status and history

The `status` field describes the standing of the decision, not the
implementation progress.

Use the status values provided by the template. A decision can be
`accepted` while implementation or verification remains outstanding.
Describe that distinction in Confirmation.

Immediately below the ADR title, maintain a dated status-history line
for each actual status transition. State who accepted or changed the
decision only when that is known. The front-matter `date` is the date of
the latest status-history entry.

Use `superseded by filename.md` when a later ADR replaces an earlier
decision. Do not add numeric prefixes to filenames.

For a small clarification that does not change the decision, amend the
existing ADR and record the amendment in its status history. For a
material change to the decision, create a new ADR that supersedes the
previous one. Preserve the old decision's text except for the necessary
status and history updates.

When only part of an earlier decision is superseded, identify the
specific points in the new ADR. The earlier ADR remains `accepted`, with
a status-history entry identifying the partial supersession.

## Evidence and implementation

Keep test logs, command output, measurements, hashes, and other
verification artifacts outside ADRs. Store durable verification records
under `docs/verification/` when that directory is established.

The ADR's Confirmation section should identify the evidence needed to
verify the decision and link to the corresponding record when it exists.
Do not claim that a decision has been implemented or verified merely
because it has been accepted.

Source code is authoritative for current behavior. Update
`docs/ARCHITECTURE.md` when an accepted decision changes the actual
architecture.

## Template and references

The template in this directory follows the Markdown Architecture
Decision Record (MADR) format.

- [Architecture Decision Records](https://adr.github.io/)
- [MADR project](https://github.com/adr/madr)
- [MADR template](https://github.com/adr/madr/blob/develop/template/adr-template.md)
