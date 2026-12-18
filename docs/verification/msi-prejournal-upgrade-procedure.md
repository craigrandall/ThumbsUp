# MSI pre-journal upgrade verification procedure

**Status:** procedure only — not executed in the Linux assessment environment.  
**Goal:** prove a real upgrade from a historical pre-journal MSI to the current MSI creates a valid ownership journal and preserves external association changes through uninstall.

## Historical MSI availability

Published GitHub release assets (not simulated seeds):

| Tag | Role | Notes |
|-----|------|--------|
| **v0.1.2** | Pre-journal MSI | Declarative COM / `.epub` / Approved under the DLL component; no ownership journal; no deferred `regsvr32` registration custom actions |
| **v0.1.3** | First journal-era MSI | Ownership engine + deferred `regsvr32`; declarative shell values removed |
| **v0.1.4** | Current released MSI | Same registration model as 0.1.3 |

Download **v0.1.2** `ThumbsUp.msi` from:

https://github.com/craigrandall/ThumbsUp/releases/tag/v0.1.2

Build or download the **new** MSI from current `main` (or v0.1.4+). Record SHA-256 of both files.

Do **not** substitute manual registry seeding for this procedure and call it an MSI upgrade test.

## Environment

- Disposable Windows admin VM or machine
- Clean of prior ThumbsUp installs (no residual HKLM shell values for our CLSID)
- Current tree at known commit (record `git rev-parse HEAD`)
- Production policy remains **Compat** (this procedure validates MSI ↔ engine wiring, not the Target flip)

## Constants (must match product)

- CLSID: `{1C4E5C2A-7E51-4F1C-8B6D-AB12CDEF3456}`
- Thumbnail ShellEx: `{e357fccd-a995-4576-b01f-234630154e96}`
- Component GUID (must not change): `9F1E0F7E-3D6C-4A2B-B0F9-1E2D8F5C7B11`
- Journal (machine): `HKLM\SOFTWARE\ThumbsUp\Ownership\v1` value `journal`

## Steps

### 0. Record inputs

```text
OLD_MSI = path to v0.1.2 ThumbsUp.msi
NEW_MSI = path to current ThumbsUp.msi
OLD_SHA = sha256(OLD_MSI)
NEW_SHA = sha256(NEW_MSI)
GIT_HEAD = git rev-parse HEAD   # of the tree that built NEW_MSI, if local
```

### 1. Install pre-journal MSI

```powershell
msiexec /i $OLD_MSI /l*v "$PWD\msi-old-install.log"
```

Snapshot (export or `reg query`):

- `HKLM\SOFTWARE\Classes\CLSID\{1C4E5C2A-…}` and `InprocServer32`
- `HKLM\SOFTWARE\Classes\.epub\ShellEx\{e357fccd-…}`
- `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved` (name = CLSID)
- Confirm **no** `HKLM\SOFTWARE\ThumbsUp\Ownership\v1\journal`

### 2. Optional: plant external association change before upgrade

```powershell
# After old install is live:
reg add "HKLM\SOFTWARE\Classes\.epub\ShellEx\{e357fccd-a995-4576-b01f-234630154e96}" /ve /d "{00000000-0000-0000-0000-00000000FACE}" /f
```

Record association value.  
**Note:** Major upgrade removes the old product first. Declarative MSI values under the old component are removed by Windows Installer; an external change to the same value may still be removed if it is the same component resource. Capture what actually remains after step 3 — this is the conflict question under test.

### 3. Upgrade to new MSI

```powershell
msiexec /i $NEW_MSI /l*v "$PWD\msi-upgrade.log"
```

Verify:

- Association is our CLSID (engine re-registered via `DllRegisterServer`)
- `HKLM\SOFTWARE\ThumbsUp\Ownership\v1` value `journal` exists and is valid JSON (version 1, managed entries, including Approved for machine)
- Component GUID for DLL unchanged in authoring / ARP
- Logs show custom actions RegisterShellDll / no dual declarative shell writes from new MSI

### 4. External change after upgrade (definitive external-preservation test)

```powershell
reg add "HKLM\SOFTWARE\Classes\.epub\ShellEx\{e357fccd-a995-4576-b01f-234630154e96}" /ve /d "{00000000-0000-0000-0000-00000000FACE}" /f
```

### 5. Repair (optional but recommended)

```powershell
msiexec /fa $NEW_MSI /l*v "$PWD\msi-repair.log"
```

Expect: association back to our CLSID; journal updated so original for association reflects the FACE handler (or equivalent capture per engine rules).

### 6. Uninstall

```powershell
msiexec /x $NEW_MSI /l*v "$PWD\msi-uninstall.log"
```

Expect:

- Association restored to FACE (if step 4/5 journal recorded it), **not** forced delete of foreign handler when current ≠ installed
- Journal removed
- Approved entry removed or restored per journal originals
- No second writer left declarative shell values from the new MSI (there are none)

## Pass criteria

| Check | Required |
|-------|----------|
| Old install had no ownership journal | Yes |
| After upgrade, valid machine journal present | Yes |
| After external change + uninstall, foreign association preserved when it was current at uninstall | Yes |
| New MSI does not author COM/Approved declaratively | Yes (authoring + post-uninstall absence of dual paths) |
| Component GUID stable | Yes |

## Limitation if historical MSI cannot be obtained

If the v0.1.2 release asset is unavailable, **do not** claim an equivalent result from registry-only seeding. Document the blocker. Seeding can still exercise the engine (unit tests do that); it does **not** exercise Windows Installer component removal interacting with the ownership engine.

## Evidence output

Write results to `docs/verification/msi-prejournal-upgrade.md` with:

- OLD_SHA, NEW_SHA, GIT_HEAD, machine name, date
- Pass/fail per check
- Paths to `.log` files (optional attach excerpts, not full multi-MB logs)
