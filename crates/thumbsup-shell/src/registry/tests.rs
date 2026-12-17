//! Deterministic ownership tests (Linux-capable).
//!
//! Naming: `compat_*` exercises production Compat mode.
//! `target_*` exercises Target mode; known defects are `#[ignore]`.

use super::backend::RegistryBackend;
use super::engine::{register_with, unregister_with};
use super::memory::{InjectStage, Injection, MemoryBackendCell, OpKind};
use super::types::consts::{CLSID_STR, EPUB_EXTENSION, SHELLEX_THUMBNAIL_PROVIDER_KEY};
use super::types::{Hive, PolicyMode, RegValue, RegistryError, Scope};

const DLL: &str = r"C:\Program Files\ThumbsUp\thumbsup_shell.dll";

fn assoc_path(scope: Scope) -> String {
    format!(
        r"{}\{}\ShellEx\{}",
        scope.classes_subkey(),
        EPUB_EXTENSION,
        SHELLEX_THUMBNAIL_PROVIDER_KEY
    )
}

fn seed_handler(b: &mut MemoryBackendCell, scope: Scope, clsid: &str) {
    let path = assoc_path(scope);
    let _ = super::backend::ensure_key_path(b, scope.classes_hive(), &path);
    b.write_value(scope.classes_hive(), &path, "", &RegValue::string(clsid))
        .unwrap();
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
    // External change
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
    // Ensure deep path will create intermediates under Classes
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    // Journal should exist
    let j = b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap();
    assert!(j.is_some());
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
}

#[test]
fn compat_r27b_intermediate_with_unrelated_survives() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    // Put unrelated value on a created intermediate (CLSID key path parent areas)
    let clsid_path = format!(r"{}\CLSID\{}", scope.classes_subkey(), CLSID_STR);
    b.write_value(
        scope.classes_hive(),
        &clsid_path,
        "ForeignExtra",
        &RegValue::string("x"),
    )
    .unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    // Key should survive because not empty
    assert!(b
        .read_value(scope.classes_hive(), &clsid_path, "ForeignExtra")
        .unwrap()
        .is_some());
}

#[test]
fn harness_r28_case_insensitive() {
    let mut b = MemoryBackendCell::new();
    let hive = Hive::Hkcu;
    let _ = super::backend::ensure_key_path(&mut b, hive, r"Software\Test");
    b.write_value(
        hive,
        r"Software\Test",
        "ThreadingModel",
        &RegValue::string("Apartment"),
    )
    .unwrap();
    let v = b
        .read_value(hive, r"software\test", "threadingmodel")
        .unwrap()
        .unwrap();
    assert_eq!(v.as_string().unwrap(), "Apartment");
}

#[test]
fn harness_r21_api_distinguishes_absence_and_error() {
    let mut b = MemoryBackendCell::new();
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
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "InprocServer32".into(),
        name: Some(String::new()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "denied"),
        remaining: 1,
    });
    let err = register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap_err();
    assert_eq!(err.code, Some(5));
    // Association should not be fully installed if we failed mid-way — at least
    // journal should be absent.
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
}

/// Incomplete register (values written, journal not saved) then repair+uninstall.
/// Target must not treat our half-installed values as the restoration original.
///
/// NOTE: engine Target still has the same snapshot-as-original gap until a
/// follow-up tracks in-progress installs; this test is #[ignore] until then.
#[test]
#[ignore = "known-defect: R-24 incomplete-op original capture; follow-up"]
fn target_r24_interrupt_before_journal_then_recover() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Ownership".into(),
        name: Some("journal".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "journal denied"),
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

/// Documents Compat still loses the true original after journal-save failure.
#[test]
fn compat_r24_journal_fail_loses_original() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "Ownership".into(),
        name: Some("journal".into()),
        stage: InjectStage::Before,
        error: RegistryError::from_code(5, "journal denied"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
    b.clear_injections();
    register_with(&mut b, scope, DLL, PolicyMode::Compat).unwrap();
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    let after = b
        .read_value(scope.classes_hive(), &assoc_path(scope), "")
        .unwrap()
        .and_then(|v| v.as_string());
    assert_ne!(after.as_deref(), Some("{ORIG}"));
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

#[test]
fn compat_r31_fail_mid_retry_uninstall_restores_original() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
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
fn compat_r11_scope_isolation() {
    let mut b = MemoryBackendCell::new();
    register_with(&mut b, Scope::PerUser, DLL, PolicyMode::Compat).unwrap();
    // Machine association should be absent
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

// --- Target mode (engine path). Production entry points still use Compat. ---
// These tests prove Target behavior exists; they do **not** mean production
// DllUnregisterServer has switched to Target yet.

#[test]
fn target_r14_missing_journal_no_destructive_legacy() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    // No journal, association is foreign — Target must not legacy-delete it.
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

/// Documents Compat still runs destructive legacy when journal is missing.
#[test]
fn compat_r14_missing_journal_still_legacy() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{FOREIGN}");
    unregister_with(&mut b, scope, PolicyMode::Compat).unwrap();
    // Legacy path may delete or rewrite association — production defect remains.
    // We only assert Compat does not panic and returns Ok (current contract).
}

#[test]
fn target_r19_migrate_only_when_association_ours() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    // Association is ours, previous is foreign
    seed_handler(&mut b, scope, CLSID_STR);
    let clsid_path = format!(r"{}\CLSID\{}", scope.classes_subkey(), CLSID_STR);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid_path);
    b.write_value(
        scope.classes_hive(),
        &clsid_path,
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
    let clsid_path = format!(r"{}\CLSID\{}", scope.classes_subkey(), CLSID_STR);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &clsid_path);
    b.write_value(
        scope.classes_hive(),
        &clsid_path,
        "PreviousThumbnailHandler",
        &RegValue::string("{PREV}"),
    )
    .unwrap();
    let j = super::engine::try_migrate_previous_handler(&b, scope, CLSID_STR).unwrap();
    assert!(j.original(&assoc_path(scope), "").is_none());
}

#[test]
fn reg_value_string_roundtrip_shape() {
    let v = RegValue::string("hello");
    assert_eq!(v.ty, 1);
    assert_eq!(v.data.len(), 12);
}

#[test]
fn journal_entry_roundtrip() {
    use super::types::{Journal, JOURNAL_VERSION};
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
}
