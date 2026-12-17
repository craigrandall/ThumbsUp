# Gap versus ADR — after ownership harness extraction + defect fixes

## Satisfied under normal operation (Compat production path)

- Original vs installed journal, conditional restore/delete on matching values
- External change detection on repair/update
- Empty created-key deletion for **recorded** keys
- Journal storage outside `Software\Classes`
- Per-user / machine scope separation
- HKCU matrix scenarios PU-01…PU-07 (existing Windows script; unchanged)
- **Intermediate key tracking** (segment walk)
- **R-24 recovery:** provisional journal save after snapshot, before managed writes
- **R-25:** cleanup errors propagate; journal retained until cleanup succeeds
- **R-31:** mid-register fail → retry → uninstall restores all managed values
- **Legacy migration** originals preserved across register snapshot
- **Journal path allow-list** validation before trust on unregister/register
- **Zero-length present values** preserved (Win32 + memory)

## Satisfied in engine Target mode (tests only; not production entry points)

- Missing journal: non-destructive when association is foreign (R-14/R-20 Target)
- Corrupt / unsupported journal: refuse mutation (R-15/R-16 Target)
- Evidence-gated `PreviousThumbnailHandler` migration (R-19)
- R-24 / R-25 Target paths covered by tests

## Unsatisfied in production (still PolicyMode::Compat)

- Production `register`/`unregister` still collapse read errors on snapshot (Compat adapter)
- Production missing/corrupt journal still enters `legacy_unregister`
- Typed read-error abort on snapshot (R-21/R-22 production Target behavior)

## Unverified / residual

- HKLM / MSI major upgrade / rollback (manual)
- Concurrent external mutation races (documented residual risk)
- Win32 zero-length behavior verified by code inspection + memory tests; confirm on Windows host

## Next explicit package

Switch production entry points from `PolicyMode::Compat` to `PolicyMode::Target` and delete the Compat adapters / `legacy_unregister` unregister path — **only after independent review of the Target-flip diff**, once the defect tests above are green on the applied tree.
