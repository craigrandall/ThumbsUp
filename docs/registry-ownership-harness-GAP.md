# Gap versus ADR — after ownership harness extraction

## Satisfied under normal operation (Compat production path)

- Original vs installed journal, conditional restore/delete on matching values
- External change detection on repair/update
- Empty created-key deletion for **recorded** keys
- Journal storage outside `Software\Classes`
- Per-user / machine scope separation
- HKCU matrix scenarios PU-01…PU-07 (existing Windows script; unchanged)
- **Intermediate key tracking** (new in this package; segment walk)

## Satisfied in engine Target mode (tests only; not production entry points)

- Missing journal: non-destructive when association is foreign (R-14/R-20 Target)
- Corrupt / unsupported journal: refuse mutation (R-15/R-16 Target)
- Evidence-gated `PreviousThumbnailHandler` migration (R-19)

## Unsatisfied in production (still PolicyMode::Compat)

- Production `register`/`unregister` still collapse read errors and bad journals
- Production missing/corrupt journal still enters `legacy_unregister`
- Typed read-error abort on snapshot (R-21/R-22 production)

## Unverified / residual

- HKLM / MSI major upgrade / rollback (manual)
- Concurrent external mutation races (documented residual risk)
- R-25 Target: fail mid-uninstall without clearing journal (partial; follow-up)

## Next explicit package

Switch production entry points from `PolicyMode::Compat` to `PolicyMode::Target` and delete the Compat adapters / `legacy_unregister` unregister path.
