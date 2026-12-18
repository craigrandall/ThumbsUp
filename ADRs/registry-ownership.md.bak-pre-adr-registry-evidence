---
status: "accepted"
date: 2026-12-09
decision-makers: Craig Randall
consulted: AI-assisted review
informed: n/a — single-developer project
---

# Preserve external registry state across ThumbsUp registration lifecycle

Accepted 2026-12-09 — Craig Randall accepted the registry ownership and
restoration policy.

Amended 2026-12-12 — Confirmation updated: implementation shipped in v0.1.3;
full scenario verification matrix remains tracked under `docs/verification/`.

## Context and Problem Statement

ThumbsUp registers a Windows shell thumbnail provider for `.epub` files.
The current implementation writes registry values, remembers a previous
handler in the provider's CLSID key, and attempts to restore that handler
during unregistration. The implementation does not reliably track which
keys and values it created, ignores restoration and deletion failures,
and can delete registry subtrees containing state it does not own.

The MSI also authors shell-registration values independently of the Rust
registration code. The registration lifecycle therefore needs one
consistent ownership policy across GUI registration, machine installation,
repair, update, rollback, and uninstall.

The decision covers ThumbsUp-managed registry state in the per-user and
machine registry scopes. It does not authorize modification or deletion of
unrelated values or keys.

## Decision Drivers

- Preserve the user's registry state and other software's registrations.
- Make install, repair, update, and uninstall repeatable.
- Distinguish ThumbsUp-created keys and values from pre-existing state.
- Recover safely from partial failures.
- Make registry behavior testable independently of the GUI and MSI.
- Avoid reporting successful registration or unregistration when required
  registry operations have failed.

## Considered Options

- Track ownership and original state for every managed registry value and
  key, and restore conditionally.
- Save only the previous `.epub` thumbnail-handler string and delete the
  provider's registry subtree during uninstall.
- Let Windows Installer own registration through declarative registry
  resources, independently of the GUI/DLL registration implementation.

## Decision Outcome

Chosen option: "Track ownership and original state for every managed
registry value and key."

The lifecycle must maintain separate records of:

1. The state that existed before ThumbsUp established its registration.
2. The exact state ThumbsUp established.
3. The keys ThumbsUp created.

The state of a registry value includes its registry type and raw data.
A string-only representation is insufficient for general restoration.

### Install

Before changing a managed value, capture its existing state. Record that
state separately from the value ThumbsUp intends to establish.

If a value already exists, its original type and data are the restoration
target. If it does not exist, record that absence.

Record each key created by ThumbsUp separately. Do not claim ownership of
a key merely because it was opened or already existed.

### Repair and update

Before re-establishing registration, compare current values with the
previously recorded ThumbsUp-established values.

If a managed value still matches the recorded ThumbsUp state, retain the
existing original-state record.

If a managed value has changed externally, capture that current state as
the new restoration target before re-establishing the ThumbsUp value.
Do not mistake the previously installed ThumbsUp value for external state.

A failed or incomplete prior operation must not be silently interpreted
as a successful external change. Preserve enough state to detect and
recover from incomplete operations.

### Uninstall

For each managed value:

- If ThumbsUp originally created the value, delete it only when its
  current type and data still match the value ThumbsUp established.
- If the value existed before ThumbsUp, restore its original type and data
  only when the current type and data still match the value ThumbsUp
  established.
- If the current value differs from the ThumbsUp-established state,
  preserve it.

For each key created by ThumbsUp, delete it only if it is empty. Never
delete a key containing values or subkeys that ThumbsUp did not create.

Use full registry paths for all restoration and deletion operations.

### Failure handling

Do not silently ignore registry read, write, restore, or deletion failures.
Return an error when a required operation fails.

Do not discard ownership records while cleanup or restoration remains
incomplete. Preserve enough information to retry safely.

Operations must be designed so that a later invocation can distinguish
a completed operation from a partially completed one.

### MSI integration

The MSI must not remain an independent authority for the same shell
registration values managed by the lifecycle implementation.

The installer must invoke the ownership-aware lifecycle for machine
registration and removal. Upgrade and rollback sequencing must preserve
the original-state record across removal of the prior product.

The existing MSI component identity and file key path must be treated
separately from registry ownership. Any migration of existing MSI-authored
registry resources must preserve Windows Installer component rules and
must be tested as an actual major upgrade and uninstall.

The GUI's per-user registration path must invoke a real per-user lifecycle
entry point. It must not rely on an unsupported `regsvr32 /i:user` path.

## Consequences

- Good, because unrelated registry values and externally changed
  associations are preserved.
- Good, because repair and update can retain a correct restoration target.
- Good, because registry ownership can be tested independently of MSI.
- Bad, because the implementation requires a durable ownership record and
  explicit handling of partial failures.
- Bad, because MSI sequencing and legacy-install migration require
  dedicated upgrade and rollback tests.
- Neutral, because machine and per-user registration share policy but
  operate in distinct registry scopes.

### Confirmation

**Implementation:** present as of v0.1.3 in `crates/thumbsup-shell/src/registry.rs` (ownership journal under `…\ThumbsUp\Ownership\v1`, per-user and machine scopes, conditional restore/delete, full paths). MSI no longer authors COM / `.epub` / Approved values declaratively; deferred `regsvr32` custom actions call `DllRegisterServer` / `DllUnregisterServer` (see CHANGELOG v0.1.3 and `installer/Product.wxs`).

**Automated / in-tree evidence today:**
- Registration engine and journal logic are in source and exercised by the Windows build path. A full matrix of install/repair/uninstall scenarios is **not** claimed as automated CI coverage.

**Verification still recommended (Windows, record under `docs/verification/`):**
- Fresh install with no previous handler.
- Fresh install with a pre-existing handler.
- Repair when the ThumbsUp registration is unchanged.
- Repair after another application changes the handler.
- Update after another application changes the handler.
- Uninstall when the ThumbsUp value is unchanged.
- Uninstall after an external application changes a managed value.
- Preservation of unrelated values and subkeys.
- Removal of ThumbsUp-created keys only when empty.
- Correct restoration of non-string registry value types and raw data.
- Recovery after injected read, write, restore, and delete failures.
- Per-user and machine registration without cross-scope deletion.
- MSI major upgrade, rollback, repair, and uninstall on Windows.

**Evidence**: `registry-ownership-matrix.md` captures install/repair/uninstall scenarios listed above.

## Pros and Cons of the Options

### Track ownership and original state for every managed registry value and key

- Good, because it preserves state that ThumbsUp did not establish.
- Good, because it handles external changes between install and uninstall.
- Good, because it provides a clear basis for recovery and testing.
- Bad, because it requires durable state and careful transaction handling.

### Save only the previous `.epub` thumbnail-handler string

- Good, because it is small and straightforward.
- Bad, because it does not track ownership of the other registration
- values or keys.
- Bad, because it cannot reliably distinguish external changes from
- ThumbsUp's own state.
- Bad, because it does not provide a general recovery model.

### Let Windows Installer own registration independently

- Good, because MSI can declaratively create and remove registry values.
- Bad, because it creates a second registration authority alongside the
  GUI and DLL lifecycle.
- Bad, because MSI resource removal can conflict with preservation of
  externally changed values.
- Bad, because the required conditional restoration policy is not
  represented by ordinary declarative registry authoring.

## More Information

Relevant implementation areas:

- `crates/thumbsup-shell/src/registry.rs`
- `crates/thumbsup-shell/src/lib.rs`
- `crates/thumbsup-shell/exports.def`
- `crates/thumbsup-config/src/regio.rs`
- `installer/Product.wxs`
- `scripts/build-installer.ps1`
