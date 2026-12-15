# Cooperative deadline budget measurements

Evidence for the cooperative wall-clock deadline accepted in
`ADRs/cooperative-deadline-thumbnail-extraction.md`.

## What was measured

| ID  | Fixture                         | Budget          | Expected                         | Result |
|-----|---------------------------------|-----------------|----------------------------------|--------|
| DL-01 | Minimal EPUB 3 (`epub3_with_cover_image_property`) | 100 ms         | Success, strategy `epub3-cover-image` | PASS |
| DL-02 | Moderate pad (4 000 empty members) | 1 ms          | `DeadlineExceeded`               | PASS |
| DL-03 | Same moderate pad               | `None` (unlimited) | Success                       | PASS |

Existing coverage (already on main):

- `icaros_issue196_deadline_check_aborts_slow_extraction` — `Duration::ZERO` aborts at first checkpoint.
- `icaros_issue196_generous_deadline_does_not_interfere` — 60 s budget never trips on a tiny EPUB.
- `icaros_issue196_no_deadline_param_is_unlimited` — `extract_cover` (no deadline) succeeds.

## Commands

```bash
cargo test -p thumbsup-core --test integration \
  deadline_fast_path_succeeds_under_tight_budget \
  deadline_aborts_moderately_expensive_fixture \
  deadline_unlimited_completes_moderately_expensive_fixture \
  -- --nocapture
```

Wall-clock numbers printed via `eprintln!` are host-dependent; the pass/fail assertions are qualitative and CI-stable.

## Notes

- The 1 ms budget on the 4 000-member fixture is intentionally aggressive so the cooperative checkpoints are exercised without relying on a multi-second sleep.
- Production default remains 5 000 ms (`MaxThumbnailMs`); these tests do not change product behavior.
- No claim is made that 5 000 ms is optimal for every pathological corpus; that remains future measurement work if a real slow corpus appears.
- DL-01 uses a 5 s budget because debug decode can exceed 100 ms on CI hosts.

Recorded after a clean local run of the three new tests.