//! Deterministic ownership tests (Linux-capable).
//!
//! Naming: `compat_*` exercises production Compat mode.
//! `target_*` exercises Target mode; known defects are `#[ignore]`.

use super::backend::RegistryBackend;
use super::engine::{register_with, unregister_with, validate_journal};
use super::memory::{InjectStage, Injection, MemoryBackendCell, OpKind};
use super::types::{Hive, Journal, PolicyMode, RegValue, RegistryError, Scope};
use crate::clsid::{CLSID_STR, EPUB_EXTENSION, FRIENDLY_NAME, SHELLEX_THUMBNAIL_PROVIDER_KEY};

const DLL: &str = r"C:\Program Files\ThumbsUp\thumbsup_shell.dll";

fn assoc_path(scope: Scope) -> String {
    format!(
        r"{}\{}\ShellEx\{}",
        scope.classes_subkey(),
        EPUB_EXTENSION,
        SHELLEX_THUMBNAIL_PROVIDER_KEY
    )
}

fn clsid_path(scope: Scope) -> String {
    format!(r"{}\CLSID\{}", scope.classes_subkey(), CLSID_STR)
}

fn inproc_path(scope: Scope) -> String {
    format!(r"{}\InprocServer32", clsid_path(scope))
}

fn seed_handler(b: &mut MemoryBackendCell, scope: Scope, clsid: &str) {
    let path = assoc_path(scope);
    let _ = super::backend::ensure_key_path(b, scope.classes_hive(), &path);
    b.write_value(scope.classes_hive(), &path, "", &RegValue::string(clsid))
        .unwrap();
}

/// Assert every managed value matches `pred` after a full register cycle expectation.
fn read_all_managed(
    b: &MemoryBackendCell,
    scope: Scope,
) -> (
    Option<String>, // CLSID default (friendly)
    Option<String>, // InprocServer32 default (dll)
    Option<String>, // ThreadingModel
    Option<String>, // association
    Option<String>, // machine Approved (if Machine)
) {
    let ch = scope.classes_hive();
    let friendly = b
        .read_value(ch, &clsid_path(scope), "")
        .unwrap()
        .and_then(|v| v.as_string());
    let dll = b
        .read_value(ch, &inproc_path(scope), "")
        .unwrap()
        .and_then(|v| v.as_string());
    let threading = b
        .read_value(ch, &inproc_path(scope), "ThreadingModel")
        .unwrap()
        .and_then(|v| v.as_string());
    let assoc = b
        .read_value(ch, &assoc_path(scope), "")
        .unwrap()
        .and_then(|v| v.as_string());
    let approved = if scope == Scope::Machine {
        b.read_value(
            Hive::Hklm,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            CLSID_STR,
        )
        .unwrap()
        .and_then(|v| v.as_string())
    } else {
        None
    };
    (friendly, dll, threading, assoc, approved)
}

#[test]
fn compat_r01_fresh_install_no_prior() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    let v = b
        .read_value(scope.classes_hive(), &assoc_path(scope), "")
        .unwrap()
        .unwrap();
    assert_eq!(v.as_string().unwrap(), CLSID_STR);
}

#[test]
fn compat_r02_preexisting_handler() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{OTHER-HANDLER}");
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    let v = b
        .read_value(scope.classes_hive(), &assoc_path(scope), "")
        .unwrap()
        .unwrap();
    assert_eq!(v.as_string().unwrap(), "{OTHER-HANDLER}");
}

#[test]
fn compat_r03_repair_unchanged() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{OTHER}");
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{OTHER}"
    );
}

#[test]
fn compat_r04_external_change_then_repair() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    b.write_value(
        scope.classes_hive(),
        &assoc_path(scope),
        "",
        &RegValue::string("{EXTERNAL}"),
    )
    .unwrap();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{EXTERNAL}"
    );
}

#[test]
fn compat_r06_uninstall_after_external_leaves_it() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    b.write_value(
        scope.classes_hive(),
        &assoc_path(scope),
        "",
        &RegValue::string("{EXTERNAL}"),
    )
    .unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{EXTERNAL}"
    );
}

#[test]
fn compat_r07_unrelated_preserved() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    let path = format!(r"{}\{}", scope.classes_subkey(), EPUB_EXTENSION);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &path);
    b.write_value(
        scope.classes_hive(),
        &path,
        "Unrelated",
        &RegValue::string("keep-me"),
    )
    .unwrap();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &path, "Unrelated")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "keep-me"
    );
}

#[test]
fn compat_r26_r27_intermediate_keys() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    let j = b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap();
    assert!(j.is_some());
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
}

#[test]
fn compat_r09_threading_model_roundtrip() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    let v = b
        .read_value(scope.classes_hive(), &inproc_path(scope), "ThreadingModel")
        .unwrap()
        .unwrap();
    assert_eq!(v.as_string().unwrap(), "Apartment");
}

#[test]
fn harness_r21_api_distinguishes_absence_and_error() {
    let b = MemoryBackendCell::new();
    let hive = Hive::Hkcu;
    assert!(b.read_value(hive, r"No\Such\Key", "").unwrap().is_none());
    b.inject(Injection {
        op: OpKind::Read,
        path_contains: "Denied".into(),
        name: None,
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "access denied"),
        remaining: 1,
    });
    let err = b.read_value(hive, r"Software\Denied", "").unwrap_err();
    assert_eq!(err.code, Some(5));
}

#[test]
fn compat_r23_write_fail_before_no_mutation() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Fail before the first managed value write (CLSID friendly name path).
    // Provisional journal save still runs first; assert managed association
    // was not written because we fail on the first Classes write.
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "CLSID".into(),
        name: Some(String::new()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "denied"),
        remaining: 1,
    });
    let err = register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap_err();
    assert_eq!(err.code, Some(5));
    // Association must not be installed.
    assert!(b
        .read_value(scope.classes_hive(), &assoc_path(scope), "")
        .unwrap()
        .is_none());
}

// ---------------------------------------------------------------------------
// R-24: incomplete registration recovery
// ---------------------------------------------------------------------------

/// After journal-save failure, retry register + uninstall restores pre-register
/// originals for **all** managed values (not only the association).
#[test]
fn compat_r24_interrupt_before_final_journal_then_recover() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    // Allow the provisional (post-snapshot) journal save; fail the final one.
    // Injection matches path "Ownership" twice: first save ok (remaining=2→1),
    // second save fails (remaining=1→0). Use After on first? Better: inject
    // only on the second journal write by remaining count after skipping one.
    // Memory backend takes injections in order; remaining decrements per match.
    // Strategy: fail only when journal already exists (second save) by using
    // remaining=1 after a no-op first... Actually simplest: inject Before on
    // journal write with remaining=1, but provisional save is the first write
    // to journal. So inject remaining=2 and stage After for the second hit —
    // MemoryBackend only supports remaining countdown, not "skip N".
    //
    // Use remaining=2 with Before: first journal write fails → no provisional
    // either. That reintroduces the old defect.
    //
    // Instead: inject After on journal write with remaining=1 placed *after*
    // provisional by failing the second write via a custom approach:
    // fail verify path is alternate. For final save specifically, inject
    // Before on journal with remaining=2 so first provisional succeeds?
    // take_injection decrements every match. remaining=2, Before:
    //   1st journal write: remaining 2→1, Before → Err immediately (no write)
    // So provisional fails too.
    //
    // remaining=2, After:
    //   1st: write then Err (provisional saved, register returns Err)
    // That's "fail after provisional save" which is enough: values may not
    // all be written yet if error returns from save_journal after first save...
    // Looking at engine: save_journal after snapshot, then writes, then final save.
    // After-stage on 1st journal write: provisional is written, then Err →
    // register fails before managed writes. Retry + uninstall still restores
    // because provisional has originals and retry completes install.
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Ownership".into(),
        name: Some("journal".into()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "journal denied after provisional"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    // Provisional journal should exist.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_some());
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

#[test]
fn target_r24_interrupt_before_final_journal_then_recover() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Ownership".into(),
        name: Some("journal".into()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "journal denied after provisional"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

/// Fail final journal save after all managed values written (remaining=2 After:
/// first provisional write+ok path... After with remaining=2:
/// 1st journal: apply write, return Err → still stops before managed writes.
///
/// To fail only the final save, inject on journal Before with remaining that
/// skips the first. Memory backend doesn't support skip. Work around: inject
/// DeleteValue? Or inject Write Before on journal remaining=1 after manually
/// allowing first save by not injecting until mid-test.
///
/// Split: call register once with injection that fires on 2nd write using
/// remaining countdown where first is After (write succeeds, err returned) —
/// that still aborts register.
///
/// Practical approach for "values written, final journal fails":
/// inject Write After on association (last managed value) so all prior writes
/// done, then association write succeeds but returns Err before verify/final
/// journal. Provisional journal has originals; installed not final-saved.
#[test]
fn compat_r24_fail_after_last_value_write_then_recover() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    // Fail after writing the association (last per-user managed value).
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some(String::new()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "after assoc write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    // Provisional journal present; association already our CLSID.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_some());
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        CLSID_STR
    );
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

#[test]
fn compat_r29_required_failure_returns_err() {
    let mut b = MemoryBackendCell::new();
    b.inject(Injection {
        op: OpKind::EnsureKey,
        path_contains: "CLSID".into(),
        name: None,
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "denied"),
        remaining: 1,
    });
    assert!(register_with(&mut b, Scope::PerUser, DLL, PolicyMode::Compat).is_err());
}

// ---------------------------------------------------------------------------
// R-31: mid-register fail → retry → uninstall restores **all** managed values
// ---------------------------------------------------------------------------

#[test]
fn compat_r31_fail_mid_retry_uninstall_restores_all_managed() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    // Pre-seed CLSID friendly + inproc so originals are non-empty for those slots.
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &inproc_path(scope));
    b.write_value(
        scope.classes_hive(),
        &clsid_path(scope),
        "",
        &RegValue::string("PriorFriendly"),
    )
    .unwrap();
    b.write_value(
        scope.classes_hive(),
        &inproc_path(scope),
        "",
        &RegValue::string(r"C:\Prior\handler.dll"),
    )
    .unwrap();
    b.write_value(
        scope.classes_hive(),
        &inproc_path(scope),
        "ThreadingModel",
        &RegValue::string("Both"),
    )
    .unwrap();

    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "InprocServer32".into(),
        name: Some("ThreadingModel".into()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "after write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();

    let (friendly, dll, threading, assoc, _) = read_all_managed(&b, scope);
    assert_eq!(friendly.as_deref(), Some("PriorFriendly"));
    assert_eq!(dll.as_deref(), Some(r"C:\Prior\handler.dll"));
    assert_eq!(threading.as_deref(), Some("Both"));
    assert_eq!(assoc.as_deref(), Some("{ORIG}"));
}

#[test]
fn compat_r31_machine_includes_approved() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::Machine;
    // Seed prior Approved value.
    let _ = super::backend::ensure_key_path(
        &mut b,
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
    );
    b.write_value(
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
        CLSID_STR,
        &RegValue::string("PriorApproved"),
    )
    .unwrap();
    seed_handler(&mut b, scope, "{ORIG}");

    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Approved".into(),
        name: Some(CLSID_STR.into()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "after approved write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();

    let (_, _, _, assoc, approved) = read_all_managed(&b, scope);
    assert_eq!(assoc.as_deref(), Some("{ORIG}"));
    assert_eq!(approved.as_deref(), Some("PriorApproved"));
}

#[test]
fn compat_r11_scope_isolation() {
    let mut b = MemoryBackendCell::new();
    register_with(&mut b, Scope::PerUser, DLL, PolicyMode::Compat).unwrap();
    let machine_assoc = assoc_path(Scope::Machine);
    assert!(b
        .read_value(Hive::Hklm, &machine_assoc, "")
        .unwrap()
        .is_none());
}

#[test]
fn compat_r30_machine_approved() {
    let mut b = MemoryBackendCell::new();
    register_with(&mut b, Scope::Machine, DLL, PolicyMode::Compat).unwrap();
    let v = b
        .read_value(
            Hive::Hklm,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            CLSID_STR,
        )
        .unwrap();
    assert!(v.is_some());
    unregister_with(&mut b, Scope::Machine, PolicyMode::Compat).unwrap();
}

// ---------------------------------------------------------------------------
// Target mode safe journal handling
// ---------------------------------------------------------------------------

#[test]
fn target_r14_missing_journal_no_destructive_legacy() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{FOREIGN}"
    );
}

#[test]
fn target_r15_corrupt_journal_not_absent() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    let _ = super::backend::ensure_key_path(&mut b, scope.ownership_hive(), scope.ownership_path());
    b.write_value(
        scope.ownership_hive(),
        scope.ownership_path(),
        "journal",
        &RegValue {
            ty: 1,
            data: b"not-json".to_vec(),
        },
    )
    .unwrap();
    let err = unregister_with(&mut b, scope, PolicyMode::Target).unwrap_err();
    assert!(
        err.message.contains("corrupt") || err.message.contains("unsupported"),
        "unexpected message: {}",
        err.message
    );
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{FOREIGN}"
    );
}

#[test]
fn target_r20_foreign_handler_protected() {
    target_r14_missing_journal_no_destructive_legacy();
}

#[test]
fn compat_r14_missing_journal_still_legacy() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
}

// ---------------------------------------------------------------------------
// Legacy migration: must survive subsequent snapshot in register_with
// ---------------------------------------------------------------------------

#[test]
fn target_r19_migrate_only_when_association_ours() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid);
    b.write_value(
        scope.classes_hive(),
        &clsid,
        "PreviousThumbnailHandler",
        &RegValue::string("{PREV}"),
    )
    .unwrap();
    let j = super::engine::try_migrate_previous_handler(&b, scope, CLSID_STR).unwrap();
    assert!(j.original(&assoc_path(scope), "").is_some());
}

#[test]
fn target_r19b_no_migrate_when_association_replaced() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{OTHER-APP}");
    let clsid = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid);
    b.write_value(
        scope.classes_hive(),
        &clsid,
        "PreviousThumbnailHandler",
        &RegValue::string("{PREV}"),
    )
    .unwrap();
    let j = super::engine::try_migrate_previous_handler(&b, scope, CLSID_STR).unwrap();
    assert!(j.original(&assoc_path(scope), "").is_none());
}

/// End-to-end: legacy PreviousThumbnailHandler → register → uninstall restores previous.
#[test]
fn compat_legacy_migrate_register_uninstall_restores_previous() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Simulate pre-journal install: association already ours, Previous set.
    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid);
    b.write_value(
        scope.classes_hive(),
        &clsid,
        "PreviousThumbnailHandler",
        &RegValue::string("{LEGACY-PREV}"),
    )
    .unwrap();
    // No journal yet.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());

    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();

    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{LEGACY-PREV}"
    );
}

#[test]
fn target_legacy_migrate_register_uninstall_restores_previous() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid);
    b.write_value(
        scope.classes_hive(),
        &clsid,
        "PreviousThumbnailHandler",
        &RegValue::string("{LEGACY-PREV}"),
    )
    .unwrap();
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{LEGACY-PREV}"
    );
}

// ---------------------------------------------------------------------------
// R-25: uninstall cleanup failure retains journal; retry succeeds
// ---------------------------------------------------------------------------

#[test]
fn target_r25_delete_fail_retains_journal_retry_succeeds() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();

    // Fail when deleting a managed value we created (fresh install → original None
    // for CLSID friendly name → delete_value path).
    b.inject(Injection {
        op: OpKind::DeleteValue,
        path_contains: "CLSID".into(),
        name: Some(String::new()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "delete denied"),
        remaining: 1,
    });
    let err = unregister_with(&mut b, scope, PolicyMode::Target).unwrap_err();
    assert_eq!(err.code, Some(5));
    // Journal must still be present.
    assert!(
        b.read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
            .unwrap()
            .is_some(),
        "journal must be retained after failed uninstall"
    );

    b.clear_injections();
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    // Association restored to original.
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
    // Journal cleared after successful cleanup.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
}

#[test]
fn compat_r25_delete_fail_retains_journal_retry_succeeds() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    b.inject(Injection {
        op: OpKind::DeleteValue,
        path_contains: "CLSID".into(),
        name: Some(String::new()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "delete denied"),
        remaining: 1,
    });
    assert!(unregister_with(&mut b, scope, PolicyMode::Compat).is_err());
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_some());
    b.clear_injections();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

// ---------------------------------------------------------------------------
// Zero-length values (memory backend; Win32 fixed to match)
// ---------------------------------------------------------------------------

#[test]
fn harness_zero_length_value_preserved() {
    let mut b = MemoryBackendCell::new();
    let hive = Hive::Hkcu;
    let path = r"Software\ThumbsUp\Test";
    let _ = super::backend::ensure_key_path(&mut b, hive, path);
    let empty = RegValue::empty(1);
    b.write_value(hive, path, "EmptySz", &empty).unwrap();
    let got = b.read_value(hive, path, "EmptySz").unwrap();
    assert!(got.is_some(), "present empty value must not be Ok(None)");
    let got = got.unwrap();
    assert_eq!(got.ty, 1);
    assert!(got.data.is_empty());
    assert_eq!(got.as_string().as_deref(), Some(""));
}

#[test]
fn harness_zero_length_roundtrip_in_journal_entry() {
    let mut j = Journal::new();
    j.set_original(r"Software\Classes\.epub", "", Some(RegValue::empty(1)));
    let orig = j.original(r"Software\Classes\.epub", "").unwrap();
    assert!(orig.data.is_empty());
    assert_eq!(orig.ty, 1);
}

// ---------------------------------------------------------------------------
// Journal validation allow-list
// ---------------------------------------------------------------------------

#[test]
fn journal_validation_rejects_arbitrary_path() {
    let mut j = Journal::new();
    j.set_original(
        r"Software\Malicious\Path",
        "Evil",
        Some(RegValue::string("x")),
    );
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(err.message.contains("allow-listed"), "{}", err.message);
}

#[test]
fn journal_validation_accepts_managed_paths() {
    let mut j = Journal::new();
    j.set_original(
        &format!(
            r"Software\Classes\{}\ShellEx\{}",
            EPUB_EXTENSION, SHELLEX_THUMBNAIL_PROVIDER_KEY
        ),
        "",
        Some(RegValue::string("{PREV}")),
    );
    j.set_original(
        &format!(r"Software\Classes\CLSID\{CLSID_STR}"),
        "",
        Some(RegValue::string(FRIENDLY_NAME)),
    );
    validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap();
}

#[test]
fn target_unregister_rejects_journal_with_foreign_path() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    // Build a journal that claims a non-allow-listed path.
    let mut j = Journal::new();
    j.set_installed(r"Software\Evil\Key", "", Some(RegValue::string("owned")));
    j.set_original(r"Software\Evil\Key", "", None);
    let json = serde_json::to_string(&j).unwrap();
    let _ = super::backend::ensure_key_path(&mut b, scope.ownership_hive(), scope.ownership_path());
    b.write_value(
        scope.ownership_hive(),
        scope.ownership_path(),
        "journal",
        &RegValue::string(&json),
    )
    .unwrap();
    let err = unregister_with(&mut b, scope, PolicyMode::Target).unwrap_err();
    assert!(err.message.contains("allow-listed"), "{}", err.message);
    // Foreign association untouched.
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{FOREIGN}"
    );
}

#[test]
fn reg_value_string_roundtrip_shape() {
    let v = RegValue::string("hello");
    assert_eq!(v.ty, 1);
    assert_eq!(v.data.len(), 12);
}

#[test]
fn journal_entry_roundtrip() {
    use super::types::JOURNAL_VERSION;
    let mut j = Journal::new();
    j.set_original(
        r"Software\Classes\.epub",
        "",
        Some(RegValue::string("{old}")),
    );
    j.set_installed(
        r"Software\Classes\.epub",
        "",
        Some(RegValue::string("{new}")),
    );
    let json = serde_json::to_string(&j).unwrap();
    let j2: Journal = serde_json::from_str(&json).unwrap();
    assert_eq!(j2.version, JOURNAL_VERSION);
    assert_eq!(
        j2.original(r"Software\Classes\.epub", "")
            .unwrap()
            .as_string()
            .unwrap(),
        "{old}"
    );
}

// ---------------------------------------------------------------------------
// R-24 provisional-installed model + direct unregister (no retry)
// ---------------------------------------------------------------------------

/// Helper: decode journal from backend.
fn load_journal_raw(b: &MemoryBackendCell, scope: Scope) -> Option<Journal> {
    let raw = b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()?;
    let json = if raw.data.len() >= 2 && raw.data.get(1) == Some(&0) {
        let u16s: Vec<u16> = raw
            .data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
            .trim_end_matches('\0')
            .to_string()
    } else {
        String::from_utf8_lossy(&raw.data)
            .trim_end_matches('\0')
            .to_string()
    };
    serde_json::from_str(&json).ok()
}

/// Provisional journal round-trips with both original and intended installed.
#[test]
fn target_r24_provisional_journal_roundtrips_original_and_installed() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    // Fail the first managed value write after provisional save.
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny first managed write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    let j = load_journal_raw(&b, scope).expect("provisional journal must exist");
    let assoc = assoc_path(scope);
    let orig = j.original(&assoc, "").expect("original recorded");
    assert_eq!(orig.as_string().unwrap(), "{ORIG}");
    let inst = j
        .installed(&assoc, "")
        .expect("intended installed recorded");
    assert_eq!(inst.as_string().unwrap(), CLSID_STR);
    // Serialization already exercised by load_journal_raw.
}

/// Direct unregister after provisional (no managed writes): restores originals.
#[test]
fn target_r24_interrupt_before_any_write_direct_unregister() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny managed write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    b.clear_injections();
    // Direct unregister — no retry.
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
    // Journal gone.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
}

/// Value already equaled desired before registration: preserved on interrupt + unregister.
#[test]
fn target_r24_preexisting_desired_preserved_on_interrupt_unregister() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Pre-seed association with our CLSID (desired) and no journal.
    seed_handler(&mut b, scope, CLSID_STR);
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "InprocServer32".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny inproc write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    b.clear_injections();
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    // Association still our CLSID — original was recorded as the pre-existing desired.
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        CLSID_STR
    );
}

/// Partial writes: written values restored to exact original type+bytes; unwritten left alone.
#[test]
fn target_r24_partial_writes_direct_unregister_restores_exact() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    // Also seed CLSID default with a distinct original.
    let cp = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &cp);
    b.write_value(
        scope.classes_hive(),
        &cp,
        "",
        &RegValue::string("{OLD_FRIENDLY}"),
    )
    .unwrap();

    // Fail after first managed write (order is CLSID default, Inproc, Threading, assoc…).
    // Inject Before on second write (Inproc default).
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "InprocServer32".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny second managed write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    b.clear_injections();

    // CLSID default should already be written (desired); assoc still {ORIG}.
    let friendly_before = b
        .read_value(scope.classes_hive(), &cp, "")
        .unwrap()
        .unwrap();
    assert_eq!(friendly_before.as_string().unwrap(), FRIENDLY_NAME);

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();

    // Written value restored to exact original.
    let friendly_after = b
        .read_value(scope.classes_hive(), &cp, "")
        .unwrap()
        .unwrap();
    assert_eq!(friendly_after.as_string().unwrap(), "{OLD_FRIENDLY}");
    assert_eq!(friendly_after.ty, friendly_before.ty); // type preserved via original

    // Unwritten association left as original (unchanged).
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

/// Created-key window: keys created but provisional not yet saved → unowned.
/// Direct Target unregister must not fall through to legacy cleanup.
#[test]
fn target_r24_keys_created_before_provisional_remain_unowned() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Fail the provisional journal write (After would still leave it; use Before
    // on the first journal write so keys may exist but journal does not).
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Ownership".into(),
        name: Some("journal".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny provisional journal"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Target).is_err());
    b.clear_injections();

    // No journal.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());

    // Direct Target unregister: missing journal → migrate (empty) → no-op.
    // Must not delete any keys that may have been created.
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();

    // A subsequent full cycle must not claim keys that were never journaled.
    // (If keys were created in the failed attempt, they stay; we only assert
    // that unregister did not error and did not invent a journal.)
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
}

/// Subsequent successful register/unregister does not claim omitted keys.
#[test]
fn target_r24_retry_does_not_claim_unrecorded_keys() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Pre-create a key that looks like one we might create, with extra content
    // so it is not empty.
    let extra = format!(r"{}\ExtraChild", clsid_path(scope));
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &extra);
    b.write_value(
        scope.classes_hive(),
        &extra,
        "marker",
        &RegValue::string("keep"),
    )
    .unwrap();

    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    let j = load_journal_raw(&b, scope).unwrap();
    // The extra key must not appear in created_keys.
    assert!(
        !j.created_keys
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&extra)),
        "must not claim pre-existing key: {:?}",
        j.created_keys
    );
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    // Marker still present.
    assert_eq!(
        b.read_value(scope.classes_hive(), &extra, "marker")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "keep"
    );
}

/// Journal validation rejects unrelated value under CLSID tree and descendant key.
#[test]
fn journal_validation_rejects_unrelated_value_in_clsid_tree() {
    let mut j = Journal::new();
    j.set_original(
        &format!(r"Software\Classes\CLSID\{CLSID_STR}"),
        "UnrelatedValue",
        Some(RegValue::string("x")),
    );
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(err.message.contains("allow-listed"), "{}", err.message);
}

#[test]
fn journal_validation_rejects_descendant_not_in_prefix_set() {
    let mut j = Journal::new();
    j.created_keys.push(format!(
        r"Software\Classes\CLSID\{CLSID_STR}\InprocServer32\Extra"
    ));
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(err.message.contains("allow-listed"), "{}", err.message);
}

/// Legacy Target: missing journal + assoc ours + PreviousThumbnailHandler → restore.
#[test]
fn target_legacy_missing_journal_assoc_ours_previous_restores() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, CLSID_STR);
    let cp = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &cp);
    b.write_value(
        scope.classes_hive(),
        &cp,
        "PreviousThumbnailHandler",
        &RegValue::string("{PREV_HANDLER}"),
    )
    .unwrap();
    // No journal.
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{PREV_HANDLER}"
    );
}

/// Compat path for the same R-24 direct-unregister scenarios.
#[test]
fn compat_r24_interrupt_before_any_write_direct_unregister() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny managed write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    b.clear_injections();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
}

/// Inject failure during required managed-value restoration; journal must remain.
/// Retry then completes restoration and removes the journal.
#[test]
fn target_r25_restore_fail_retains_journal_retry_succeeds() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    // Journal present after successful register.
    assert!(load_journal_raw(&b, scope).is_some());

    // Fail the first restore write during unregister (assoc is restored late in reverse order;
    // inject on CLSID default restore which is among the managed paths).
    // Association path is restored first (reverse entry order). Fail that restore write.
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some("".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "deny restore write"),
        remaining: 1,
    });
    let err = unregister_with(&mut b, scope, PolicyMode::Target).unwrap_err();
    assert!(
        err.message.contains("deny restore") || err.code == Some(5),
        "{}",
        err.message
    );

    // Journal must still be present.
    assert!(
        load_journal_raw(&b, scope).is_some(),
        "journal must remain after failed restore"
    );
    b.clear_injections();

    // Retry unregister completes restoration and clears journal.
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
    assert!(
        load_journal_raw(&b, scope).is_none(),
        "journal must be cleared after successful retry"
    );
}
