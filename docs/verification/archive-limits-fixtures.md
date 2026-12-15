# Archive resource-limit fixtures

Evidence for the hard caps accepted in
`ADRs/archive-resource-limits.md`.

Constants under test (from `crates/thumbsup-core/src/cover.rs`):

| Constant               | Value  |
|------------------------|--------|
| `MAX_ARCHIVE_ENTRIES`  | 50_000 |
| `MAX_INNER_FILE_BYTES` | 64 MiB |

## Scenarios

| ID   | Scenario                                      | Expected                                              | Result | Notes |
|------|-----------------------------------------------|-------------------------------------------------------|--------|-------|
| AL-01 | Central-directory entry count > 50_000       | `EpubError::TooLarge`, strategy `"too-many-entries"` | PASS   | `refuses_too_many_archive_entries` |
| AL-02 | Declared uncompressed size > 64 MiB (fraud)  | `EpubError::TooLarge` before large allocation         | PASS   | `refuses_declared_oversized_inner_member` (header patch) |
| AL-03 | Actual bytes read > 64 MiB (`take()` guard)  | `EpubError::TooLarge` after bounded read              | PASS   | `refuses_actual_oversized_inner_member` (`#[ignore]` by default) |

## How the fixtures are built

- **AL-01** – `epub_with_extra_entries(50_000)` adds 50 000 empty stored members on top of a minimal valid EPUB 3.
- **AL-02** – Normal small EPUB, then `patch_uncompressed_size` rewrites the local-file and central-directory uncompressed-size fields to 65 MiB.
- **AL-03** – Real 65 MiB payload written as the cover member. Marked `#[ignore]` so ordinary CI stays light; confirmed manually.

## Commands that produced this evidence

```bash
# Routine (AL-01 + AL-02) – part of the full integration suite
cargo test -p thumbsup-core --test integration

# Explicit confirmation of the take() guard (AL-03)
cargo test -p thumbsup-core --test integration refuses_actual_oversized_inner_member -- --ignored
```

Recorded 2026-12-15 after a clean run of the non-ignored tests plus the manual `#[ignore]` confirmation.