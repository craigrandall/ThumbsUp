# Focused defect fixes (pre–Target flip)

Accepted baseline: ownership extraction package. Production remains `PolicyMode::Compat`.
These changes fix the issues called out before any production Target flip.

## R-24 — Provisional-installed model (interrupted registration recovery)

**Defect:** Values could be written before the ownership journal recorded both
originals and intended installed snapshots. A failure left managed values
half-installed and unregister (especially without a retry) could skip restoration
or, under weaker rules, claim pre-existing desired values as ours to delete.

**Fix (strongest ownership guarantee):**

1. Snapshot originals (see arm below).
2. Record *intended* `installed = desired` for every managed entry in memory.
3. Ensure key paths; collect `created_keys` into the journal.
4. Persist the **provisional** journal (originals + intended installed + created_keys)
   **before** any managed value write.
5. Write managed values; verify; final journal save.

Unregister uses the single rule `current == installed` for both completed and
interrupted registration. No `installed is None AND current == desired` exception.

**Snapshot arm for pre-existing desired:** when there is no prior journal entry and
the live value already equals `desired`, record `original = Some(desired)` (not
`None`). Without journal evidence we must not treat that value as created-by-us;
an interrupted register + unregister restores the same bytes (no-op) rather than
deleting foreign content.

**Documentation:** `installed` in the provisional journal is the *expected*
ThumbsUp value, not proof that the write has already occurred.

**Created-key policy (conservative):**

- Keys are created and recorded, then the provisional journal is saved once.
- The only remaining window is the `ensure_key_path` loop itself.
- Keys not present in a persisted journal are **unowned**. Retry never infers
  ownership solely from a key's current existence. Unrecorded keys may remain.
- Target + missing journal: evidence-gated migrate only. A missing journal is
  never treated as proof of a legacy installation that authorizes deletion of
  unrecorded keys.

**Tests:**

- `target_r24_provisional_journal_roundtrips_original_and_installed`
- `target_r24_interrupt_before_any_write_direct_unregister`
- `target_r24_preexisting_desired_preserved_on_interrupt_unregister`
- `target_r24_partial_writes_direct_unregister_restores_exact`
- `target_r24_keys_created_before_provisional_remain_unowned`
- `target_r24_retry_does_not_claim_unrecorded_keys`
- `compat_r24_interrupt_before_any_write_direct_unregister`
- Existing retry-path tests retained and still pass under the new model.

## R-25 — Propagate cleanup errors; retain journal; journal delete last

**Defect:** Journal could be cleared even when cleanup failed; empty ownership-key
removal failure after journal delete could turn a successful uninstall into an error.

**Fix:** Required restores/deletes and `clear_journal` (journal value) propagate
errors. Journal value is deleted only after successful managed-value restoration
and recorded empty-key cleanup. Removal of the now-empty ownership key is
best-effort only.

**Tests:**

- `target_r25_delete_fail_retains_journal_retry_succeeds`
- `compat_r25_delete_fail_retains_journal_retry_succeeds`

## Zero-length values

**Defect:** Win32 backend returned `Ok(None)` when `RegQueryValueExW` reported size 0.

**Fix:** Return `Ok(Some(RegValue { ty, data: vec![] }))` when the value is present
with zero bytes. Memory backend already preserved empty data.

**Tests:**

- `harness_zero_length_value_preserved`
- `harness_zero_length_roundtrip_in_journal_entry`
- (Package also requires a Windows-only `Win32Backend` zero-length round-trip test
  in the full tree.)

## Legacy migration vs snapshot overwrite

**Defect:** Migration recorded the association original, but snapshot could overwrite
it; migrate did not set `installed`, so Target unregister matching could skip restore.

**Fix:** `snapshot_originals` keeps an existing journal entry’s original. Migrate
records both `original = previous` and `installed = current (ours)`.

**Tests:**

- `compat_legacy_migrate_register_uninstall_restores_previous`
- `target_legacy_migrate_register_uninstall_restores_previous`
- `target_legacy_missing_journal_assoc_ours_previous_restores`

## Journal path allow-list (exact pairs)

**Defect:** Subtree-based allow-list permitted unrelated values and descendant keys
inside CLSID/association trees.

**Fix:** `validate_journal` checks every entry against the exact `(path, name)` set
from `managed_values` and every `created_keys` entry against the exact intermediate
prefixes of those managed paths.

**Tests:**

- `journal_validation_rejects_arbitrary_path`
- `journal_validation_accepts_managed_paths`
- `journal_validation_rejects_unrelated_value_in_clsid_tree`
- `journal_validation_rejects_descendant_not_in_prefix_set`
- `target_unregister_rejects_journal_with_foreign_path`

## Production Target flip readiness (compilation only)

`PolicyMode::Target` and all safe classification arms (Corrupt / Unsupported /
Unreadable → `Err`, no Classes mutation) compile in non-test builds. Production
entry points still call `PolicyMode::Compat`. The flip remains a separate package.

## Gate script

`scripts/gate.ps1` (when present in the full tree) must check `$LASTEXITCODE`
immediately after every native command. Usage comment: `.\scripts\gate.ps1`.
Local code gate stays distinct from the Windows HKCU integration matrix and MSI
verification; re-run the registry matrix against the resulting code and retain
evidence.

## Production Target flip

**Not included.** Per request, the Target flip stays a separate package after these
fixes independently pass their tests. Production entry points still call
`PolicyMode::Compat`.
