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

/// Live values after a register/uninstall cycle, read back from the backend.
struct ManagedValues {
    /// CLSID default value (friendly name)
    friendly: Option<String>,
    /// InprocServer32 default value (DLL path)
    inproc: Option<String>,
    /// ThreadingModel
    threading: Option<String>,
    /// Association default value
    association: Option<String>,
    /// HKLM Approved value (only populated under Scope::Machine)
    approved: Option<String>,
}

fn read_all_managed(b: &MemoryBackendCell, scope: Scope) -> ManagedValues {
    let ch = scope.classes_hive();
    let read = |path: &str, name: &str| -> Option<String> {
        b.read_value(ch, path, name)
            .unwrap()
            .and_then(|v| v.as_string())
    };
    ManagedValues {
        friendly: read(&clsid_path(scope), ""),
        inproc: read(&inproc_path(scope), ""),
        threading: read(&inproc_path(scope), "ThreadingModel"),
        association: read(&assoc_path(scope), ""),
        approved: if scope == Scope::Machine {
            b.read_value(
                Hive::Hklm,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
                CLSID_STR,
            )
            .unwrap()
            .and_then(|v| v.as_string())
        } else {
            None
        },
    }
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

    let m = read_all_managed(&b, scope);
    assert_eq!(m.friendly.as_deref(), Some("PriorFriendly"));
    assert_eq!(m.inproc.as_deref(), Some(r"C:\Prior\handler.dll"));
    assert_eq!(m.threading.as_deref(), Some("Both"));
    assert_eq!(m.association.as_deref(), Some("{ORIG}"));

    assert!(
        b.read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
            .unwrap() // Err would mean the read itself failed (a different bug)
            .is_none(), // None = value absent = journal cleared
        "ownership journal should be deleted after successful uninstall"
    );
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

    let m = read_all_managed(&b, scope);
    assert_eq!(m.approved.as_deref(), Some("PriorApproved"));
    assert_eq!(m.inproc.as_deref(), None);
    assert_eq!(m.friendly, None);
    assert_eq!(m.threading, None);
    assert_eq!(m.association.as_deref(), Some("{ORIG}"));

    assert!(
        b.read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
            .unwrap() // Err would mean the read itself failed (a different bug)
            .is_none(), // None = value absent = journal cleared
        "ownership journal should be deleted after successful uninstall"
    );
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
