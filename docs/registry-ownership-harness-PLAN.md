# Registry ownership extraction — implementation plan (APPLY package)

Status: extraction + deterministic harness only.  
**Not in this package:** production flips for typed read-error handling, safe journal classification on unregister, or removal of destructive `legacy_unregister`.

---

## 1. Compatibility shim

Production entry points always call the **shared engine**:

```text
DllRegisterServer / DllInstall / DllUnregisterServer
  → registry::register / unregister
    → engine::register_with / unregister_with(..., PolicyMode::Compat, Win32Backend)
```

| Layer | Role |
|-------|------|
| `engine.rs` | Single ownership policy implementation |
| `PolicyMode::Compat` | Temporary adapters **inside** the engine |
| `PolicyMode::Target` | Required end-state behavior (tests only in this package) |

**Compat preserves (documented):**

1. **Read collapse:** backend `Err` and absence both surface to policy as “no value” when snapshotting managed values (same as today’s `read_raw` → `Option`).
2. **Journal load collapse:** corrupt JSON, unsupported version, and unreadable journal value all become `Missing` for the **unregister** decision path.
3. **Missing journal → `legacy_unregister`:** best-effort association/CLSID cleanup (including risk to foreign handlers).

**Compat does not preserve (narrow, deliberate improvement in this package):**

- Intermediate-key tracking via segment walk (see §5). Journal may list more created prefixes; cleanup still only deletes empty recorded keys.

**Follow-up package (explicit next step, not this APPLY):**

- Switch production to `PolicyMode::Target` (or delete Compat).
- Remove `legacy_unregister` as an unregister path.
- Win32 `read_value` returns `Err` for non-absence failures; policy aborts on snapshot read errors.
- Classification: Corrupt / Unsupported / Unreadable → `Err`, no Classes mutation.

Tests label mode explicitly (`compat_` vs `target_`). Target tests that fail under current production logic are `#[ignore = "known-defect: R-xx; production still PolicyMode::Compat"]` so CI does not imply production is fixed.

---

## 2. Legacy `PreviousThumbnailHandler` migration

**Evidence required before treating legacy data as a restoration target:**

Migration into a journal is allowed only when **all** hold:

1. Ownership journal is **Missing** (not corrupt/unsupported/unreadable).
2. `PreviousThumbnailHandler` under our CLSID key is non-empty and not our CLSID string.
3. **Current** `.epub` ShellEx thumbnail association default value equals **our** CLSID (association still belongs to ThumbsUp).

If (3) fails (another application replaced the association), **do not** migrate that previous string as the original for the association, and **do not** overwrite or delete the current association during any legacy path.

| Case | Expected |
|------|----------|
| Journal missing, association still our CLSID, PreviousThumbnailHandler set | Migrate original = previous; policy uninstall can restore it |
| Journal missing, association replaced by other app | No migrate of foreign current value as “ours”; foreign association left intact |
| Journal missing, no PreviousThumbnailHandler, association ours | Policy/created cleanup only; no invented original |

Tests: `r19_legacy_migrate_when_association_still_ours`, `r19b_no_migrate_when_association_replaced`.

In **Compat** unregister, today’s `legacy_unregister` may still run when journal is missing; Target mode tests assert the safe rules above and remain ignored until the follow-up package.

---

## 3. R-ID status model

Each R-ID is tagged:

- **Harness** — backend/journal mechanics only  
- **Compat (production)** — behavior production has today via `PolicyMode::Compat`  
- **Target** — required behavior; may be ignore-known-defect until follow-up  

| Id | Assertion (summary) | Mode under test | Expected now |
|----|---------------------|-----------------|--------------|
| R-01 | Fresh install writes desired; originals absent | Compat | Pass |
| R-02 | Preexisting handler captured as original | Compat | Pass |
| R-03 | Repair unchanged keeps original | Compat | Pass |
| R-04 | External change updates restoration target | Compat | Pass |
| R-05 | Uninstall matching → restore/delete | Compat | Pass |
| R-06 | Uninstall after external → leave | Compat | Pass |
| R-07 | Unrelated values preserved | Compat | Pass |
| R-08 | Created key with extra content not deleted | Compat | Pass |
| R-09 | Raw type+data restore equality | Compat | Pass |
| R-10 | Journal path outside Classes | Compat | Pass |
| R-11 | Per-user vs machine isolation | Compat | Pass |
| R-12 | Deepest-first key cleanup order | Compat | Pass |
| R-13 | verify_association mismatch → Err | Compat | Pass |
| R-14 | Missing journal must not destructive-legacy (Target) | Target | Ignore fail |
| R-15 | Corrupt journal ≠ Missing; no legacy | Target | Ignore fail |
| R-16 | Unsupported version ≠ Missing; no legacy | Target | Ignore fail |
| R-17 | Unreadable journal → error; no legacy | Target | Ignore fail |
| R-18 | Valid journal uses policy path | Compat | Pass |
| R-19 | Migrate only with evidence association still ours | Target (+ partial Compat) | See tests |
| R-20 | Foreign handler protected on bad/missing journal | Target | Ignore fail |
| R-21 | API distinguishes Ok(None) vs Err (**harness** + Target policy) | Harness Pass; Target policy Ignore | |
| R-22 | Read error must not become false absent original | Target | Ignore fail |
| R-23 | Write fail **before** mutation: tree unchanged, Err | Harness + Compat | Pass |
| R-24 | After successful value writes, fail before final journal save: provisional journal has originals; **retry register** then **unregister** restores pre-register originals | Compat + Target | Pass (provisional save) |
| R-25 | Uninstall cleanup failure does not clear journal; retry succeeds | Compat + Target | Pass |
| R-26 | Intermediate keys recorded | Compat (this package) | Pass |
| R-27 | Intermediate empty keys cleaned; non-empty survive | Compat | Pass |
| R-28 | Case-insensitive key/value names | Harness | Pass |
| R-29 | Required failure returns Err (not Ok) — **not** the same as R-21 | Compat | Pass |
| R-30 | Machine Approved value only in machine scope | Compat | Pass |
| R-31 | Inject fail mid-register (after some writes); retry register; uninstall restores **all** managed originals (CLSID, InprocServer32, ThreadingModel, association, Approved) | Compat | Pass |

**R-21 vs R-29:** R-21 is the three-way read result and policy use of `Err`. R-29 is only that failed required ops return `Err` to the caller (already true for many write failures).

**R-24 / R-31 expected state:**

1. Start: optional pre-existing association A.  
2. Register begins; N values written; fail before `save_journal` (After-stage injection on journal write or explicit interrupt).  
3. Observe: managed values partially/fully ThumbsUp; journal missing or stale.  
4. Clear injection; `register` again (repair path).  
5. `unregister`: finals must match **pre-step-1** originals (or absent), not a half-installed ThumbsUp-only state claimed as original.

---

## 4. Failure recovery boundaries

| Boundary | After failure | Retry + uninstall expectation |
|----------|---------------|-------------------------------|
| Write value N fails **Before** | Values 1..N-1 may exist; journal not updated for this attempt | Retry completes install; uninstall restores pre-attempt originals |
| Write value N fails **After** (applied then Err) | Value N present; journal maybe incomplete | Same |
| verify_association fails | Values written; journal **not** saved (engine saves after verify) | Retry or unregister-without-journal per mode |
| save_journal fails | Values written; no new journal | Repair register re-snapshots; uninstall uses journal if later saved |
| Uninstall value restore fails (Target) | Journal retained | Retry unregister |

Engine order: snapshot → **save provisional journal (originals)** → write values → verify → save final journal. Unregister: validate allow-list → conditional restores (errors propagate) → delete empty created keys → clear journal only after successful cleanup (Compat and Target).

---

## 5. Intermediate keys (in this package)

Deliberate, narrow behavior improvement:

- `ensure_key_path` walks segments; every newly created prefix is recorded in `created_keys`.
- Unregister deletes recorded keys deepest-first only when empty.
- Keys that later gain unrelated values/subkeys survive.

Tests: `r26_intermediate_keys_recorded`, `r27_intermediate_empty_cleaned`, `r27b_intermediate_with_unrelated_survives`.

---

## 6. Build verification

| Build | Command | Expect |
|-------|---------|--------|
| Linux tests | `cargo test -p thumbsup-shell --lib` | Engine + memory tests run |
| Linux normal | `cargo check -p thumbsup-shell` | Empty/non-COM lib, no Win32 | 
| Windows production | `cargo build -p thumbsup-shell --target x86_64-pc-windows-msvc` | DLL + Compat engine + Win32 backend |

Existing `scripts/verify-registry-ownership.ps1` remains a separate Windows verification layer (unchanged).

Module structure:

```text
src/lib.rs              # no crate-level cfg(windows); gate COM modules
src/clsid.rs            # string constants always; GUID under cfg(windows)
src/registry/mod.rs     # cfg(any(windows, test))
src/registry/types.rs
src/registry/backend.rs
src/registry/engine.rs
src/registry/memory.rs  # cfg(test)
src/registry/win32.rs   # cfg(windows)
src/registry/tests.rs   # cfg(test)
```

---

## 7. Win32 reads

- **Absent key** and **absent value** both yield `Ok(None)` for `read_value` (intentional; policy does not need the distinction for ownership).
- Distinction that matters: **Ok(None)** vs **Err** (access denied, etc.).
- Map codes returned **directly** by `RegOpenKeyExW` / `RegQueryValueExW` (and other `Reg*` APIs). Do **not** call `GetLastError()` for these paths.
- Not-found codes (`ERROR_FILE_NOT_FOUND`, `ERROR_PATH_NOT_FOUND`) → `Ok(None)`. Other non-success → `Err`.

---

## 8. Gap-versus-ADR (this package)

| Area | Normal op | Failure recovery |
|------|-----------|------------------|
| Ownership journal policy (happy path) | Satisfied | Injection tests add coverage (R-24, R-31) |
| Intermediate key tracking | **Improved in this package** | — |
| Deterministic Linux tests | **Added** | — |
| Read error vs absence in production | Still collapsed (Compat) | Target tests ignored |
| Corrupt/unsupported journal | Still → legacy risk (Compat) | Target tests ignored |
| Destructive legacy unregister | Still present (Compat) | Follow-up removes |

---

## 9. Out of scope (do not expand)

- Transaction/2PC framework  
- MSI sequencing changes  
- HKLM integration matrix automation  
- Removing Compat in this APPLY  
- New crate  
