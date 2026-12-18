//! Deterministic ownership tests. `compat_*` = production Compat; `target_*` = Target.

use super::backend::RegistryBackend;
use super::engine::{register_with, unregister_with, validate_journal};
use super::memory::{InjectStage, Injection, MemoryBackendCell, OpKind};
use super::types::{Hive, Journal, JournalEntry, PolicyMode, RegValue, RegistryError, Scope};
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
    assert!(b
        .read_value(scope.classes_hive(), &assoc_path(scope), "")
        .unwrap()
        .is_none());
}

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
    b.inject(Injection {
        op: OpKind::Write,
        path_contains: "ShellEx".into(),
        name: Some(String::new()),
        stage: InjectStage::After,
        error: RegistryError::from_code(5, "after assoc write"),
        remaining: 1,
    });
    assert!(register_with(&mut b, scope, DLL, PolicyMode::Compat).is_err());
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

#[test]
fn compat_r31_fail_mid_retry_uninstall_restores_all_managed() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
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

#[test]
fn target_r25_delete_fail_retains_journal_retry_succeeds() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();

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
    assert!(
        b.read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
            .unwrap()
            .is_some(),
        "journal must be retained after failed uninstall"
    );

    b.clear_injections();
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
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

#[test]
fn target_r24_provisional_journal_roundtrips_original_and_installed() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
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
}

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
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "{ORIG}"
    );
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
}

#[test]
fn target_r24_preexisting_desired_preserved_on_interrupt_unregister() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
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
    assert_eq!(
        b.read_value(scope.classes_hive(), &assoc_path(scope), "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        CLSID_STR
    );
}

#[test]
fn target_r24_partial_writes_direct_unregister_restores_exact() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    let cp = clsid_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, scope.classes_hive(), &cp);
    b.write_value(
        scope.classes_hive(),
        &cp,
        "",
        &RegValue::string("{OLD_FRIENDLY}"),
    )
    .unwrap();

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

    let friendly_before = b
        .read_value(scope.classes_hive(), &cp, "")
        .unwrap()
        .unwrap();
    assert_eq!(friendly_before.as_string().unwrap(), FRIENDLY_NAME);

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();

    let friendly_after = b
        .read_value(scope.classes_hive(), &cp, "")
        .unwrap()
        .unwrap();
    assert_eq!(friendly_after.as_string().unwrap(), "{OLD_FRIENDLY}");
    assert_eq!(friendly_after.ty, friendly_before.ty); // type preserved via original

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
#[test]
fn target_r24_keys_created_before_provisional_remain_unowned() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    let ch = scope.classes_hive();
    let cp = clsid_path(scope);
    let ip = inproc_path(scope);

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

    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());

    // key_is_empty conflates missing with empty; ensure_key is false iff leaf exists.
    assert!(
        !b.ensure_key(ch, &cp).unwrap(),
        "CLSID key should already exist after failed provisional"
    );
    assert!(
        !b.ensure_key(ch, &ip).unwrap(),
        "InprocServer32 key should already exist after failed provisional"
    );

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert!(
        !b.ensure_key(ch, &cp).unwrap(),
        "unowned CLSID key must survive Target unregister"
    );
    assert!(
        !b.ensure_key(ch, &ip).unwrap(),
        "unowned InprocServer32 key must survive Target unregister"
    );
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());

    b.write_value(ch, &cp, "", &RegValue::string("PreExistingFriendly"))
        .unwrap();
    b.write_value(
        ch,
        &ip,
        "",
        &RegValue::string(r"C:\PreExisting\handler.dll"),
    )
    .unwrap();
    b.write_value(ch, &ip, "ThreadingModel", &RegValue::string("Both"))
        .unwrap();

    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    let j = load_journal_raw(&b, scope).expect("journal after successful register");

    for (path, name) in [
        (cp.as_str(), ""),
        (ip.as_str(), ""),
        (ip.as_str(), "ThreadingModel"),
    ] {
        let entry = j
            .entries
            .iter()
            .find(|e| e.full_path.eq_ignore_ascii_case(path) && e.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("missing journal entry for {path}\\{name}"));
        assert!(
            entry.original.is_some(),
            "pre-existing {path}\\{name} must be recorded as original"
        );
        assert!(
            !entry.we_created_value,
            "pre-existing {path}\\{name} must not set we_created_value"
        );
    }
    assert!(
        !j.created_keys
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&cp) || k.eq_ignore_ascii_case(&ip)),
        "pre-existing keys must not appear in created_keys: {:?}",
        j.created_keys
    );

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());
    assert_eq!(
        b.read_value(ch, &cp, "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "PreExistingFriendly"
    );
    assert_eq!(
        b.read_value(ch, &ip, "")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        r"C:\PreExisting\handler.dll"
    );
    assert_eq!(
        b.read_value(ch, &ip, "ThreadingModel")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "Both"
    );
}

#[test]
fn target_r24_retry_does_not_claim_unrecorded_keys() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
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
    assert!(
        !j.created_keys
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&extra)),
        "must not claim pre-existing key: {:?}",
        j.created_keys
    );
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    assert_eq!(
        b.read_value(scope.classes_hive(), &extra, "marker")
            .unwrap()
            .unwrap()
            .as_string()
            .unwrap(),
        "keep"
    );
}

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
#[test]
fn target_r25_restore_fail_retains_journal_retry_succeeds() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::PerUser;
    seed_handler(&mut b, scope, "{ORIG}");
    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    assert!(load_journal_raw(&b, scope).is_some());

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

    assert!(
        load_journal_raw(&b, scope).is_some(),
        "journal must remain after failed restore"
    );
    b.clear_injections();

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

#[test]
fn journal_validation_rejects_duplicate_entries_case_insensitive() {
    let mut j = Journal::new();
    let path = format!(r"Software\Classes\CLSID\{CLSID_STR}");
    j.set_original(&path, "", Some(RegValue::string("a")));
    j.entries.push(JournalEntry {
        full_path: path.to_ascii_lowercase(),
        name: String::new(),
        original: Some(RegValue::string("a")),
        installed: None,
        we_created_value: false,
    });
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(
        err.message.contains("duplicate"),
        "unexpected: {}",
        err.message
    );
}

#[test]
fn journal_validation_rejects_contradictory_duplicate_entries() {
    let mut j = Journal::new();
    let path = format!(r"Software\Classes\CLSID\{CLSID_STR}");
    j.set_original(&path, "", Some(RegValue::string("a")));
    j.entries.push(JournalEntry {
        full_path: path.to_ascii_uppercase(),
        name: String::new(),
        original: Some(RegValue::string("b")),
        installed: None,
        we_created_value: false,
    });
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(
        err.message.contains("duplicate") && err.message.contains("contradictory"),
        "unexpected: {}",
        err.message
    );
}

#[test]
fn journal_validation_rejects_duplicate_created_keys_case_insensitive() {
    let mut j = Journal::new();
    let k = format!(r"Software\Classes\CLSID\{CLSID_STR}");
    j.created_keys.push(k.clone());
    j.created_keys.push(k.to_ascii_lowercase());
    let err = validate_journal(Scope::PerUser, &j, CLSID_STR).unwrap_err();
    assert!(
        err.message.contains("duplicate") && err.message.contains("created_key"),
        "unexpected: {}",
        err.message
    );
}

/// Machine pre-journal: association ours + Previous + prior Approved + live COM values.
/// Target register must create a full journal; uninstall restores previous association
/// and prior Approved value.
#[test]
fn target_machine_legacy_migrate_register_uninstall_restores_previous() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::Machine;
    let ch = scope.classes_hive();

    // Live pre-journal machine registration (no ownership journal).
    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let inproc = inproc_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, ch, &clsid);
    let _ = super::backend::ensure_key_path(&mut b, ch, &inproc);
    b.write_value(ch, &clsid, "", &RegValue::string(FRIENDLY_NAME))
        .unwrap();
    b.write_value(
        ch,
        &clsid,
        "PreviousThumbnailHandler",
        &RegValue::string("{LEGACY-PREV}"),
    )
    .unwrap();
    b.write_value(
        ch,
        &inproc,
        "",
        &RegValue::string(r"C:\Old\thumbsup_shell.dll"),
    )
    .unwrap();
    b.write_value(
        ch,
        &inproc,
        "ThreadingModel",
        &RegValue::string("Apartment"),
    )
    .unwrap();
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

    assert!(
        b.read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
            .unwrap()
            .is_none(),
        "precondition: no ownership journal"
    );

    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();

    let j = load_journal_raw(&b, scope).expect("register must create ownership journal");
    assert!(
        j.original(&assoc_path(scope), "").is_some(),
        "journal must record association original from PreviousThumbnailHandler"
    );
    assert_eq!(
        j.original(&assoc_path(scope), "")
            .and_then(|v| v.as_string())
            .as_deref(),
        Some("{LEGACY-PREV}")
    );
    assert!(
        j.installed(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            CLSID_STR
        )
        .is_some(),
        "journal must include machine Approved installed value"
    );
    assert!(
        j.original(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            CLSID_STR
        )
        .is_some(),
        "journal must record prior Approved as original"
    );

    let (_, dll, threading, assoc, approved) = read_all_managed(&b, scope);
    assert_eq!(assoc.as_deref(), Some(CLSID_STR));
    assert_eq!(dll.as_deref(), Some(DLL));
    assert_eq!(threading.as_deref(), Some("Apartment"));
    assert_eq!(approved.as_deref(), Some(FRIENDLY_NAME));

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();

    let (_, _, _, assoc_after, approved_after) = read_all_managed(&b, scope);
    assert_eq!(
        assoc_after.as_deref(),
        Some("{LEGACY-PREV}"),
        "uninstall must restore previous association"
    );
    assert_eq!(
        approved_after.as_deref(),
        Some("PriorApproved"),
        "uninstall must restore prior Approved value"
    );
    assert!(
        load_journal_raw(&b, scope).is_none(),
        "journal must be cleared after successful uninstall"
    );
}

/// Machine pre-journal: association is ours but PreviousThumbnailHandler is absent.
/// Target uninstall without a prior repair must not invent ownership — association stays.
#[test]
fn target_machine_prejournal_no_previous_unregister_leaves_association() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::Machine;
    let ch = scope.classes_hive();

    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let inproc = inproc_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, ch, &clsid);
    let _ = super::backend::ensure_key_path(&mut b, ch, &inproc);
    b.write_value(ch, &clsid, "", &RegValue::string(FRIENDLY_NAME))
        .unwrap();
    b.write_value(ch, &inproc, "", &RegValue::string(DLL))
        .unwrap();
    b.write_value(
        ch,
        &inproc,
        "ThreadingModel",
        &RegValue::string("Apartment"),
    )
    .unwrap();
    let _ = super::backend::ensure_key_path(
        &mut b,
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
    );
    b.write_value(
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
        CLSID_STR,
        &RegValue::string(FRIENDLY_NAME),
    )
    .unwrap();

    assert!(b
        .read_value(ch, &clsid, "PreviousThumbnailHandler")
        .unwrap()
        .is_none());
    assert!(b
        .read_value(scope.ownership_hive(), scope.ownership_path(), "journal")
        .unwrap()
        .is_none());

    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();

    let (_, dll, _, assoc, approved) = read_all_managed(&b, scope);
    assert_eq!(
        assoc.as_deref(),
        Some(CLSID_STR),
        "without Previous or journal, Target must not remove our association"
    );
    assert_eq!(dll.as_deref(), Some(DLL));
    assert_eq!(approved.as_deref(), Some(FRIENDLY_NAME));
    assert!(
        load_journal_raw(&b, scope).is_none(),
        "unregister must not create a journal"
    );
}

/// Machine pre-journal without Previous: completed Target register creates a full journal
/// (including Approved). Subsequent uninstall uses that journal (no legacy cleanup).
#[test]
fn target_machine_prejournal_no_previous_register_creates_journal() {
    let mut b = MemoryBackendCell::new();
    let scope = Scope::Machine;
    let ch = scope.classes_hive();

    seed_handler(&mut b, scope, CLSID_STR);
    let clsid = clsid_path(scope);
    let inproc = inproc_path(scope);
    let _ = super::backend::ensure_key_path(&mut b, ch, &clsid);
    let _ = super::backend::ensure_key_path(&mut b, ch, &inproc);
    b.write_value(ch, &clsid, "", &RegValue::string(FRIENDLY_NAME))
        .unwrap();
    b.write_value(
        ch,
        &inproc,
        "",
        &RegValue::string(r"C:\Old\thumbsup_shell.dll"),
    )
    .unwrap();
    b.write_value(
        ch,
        &inproc,
        "ThreadingModel",
        &RegValue::string("Apartment"),
    )
    .unwrap();
    let _ = super::backend::ensure_key_path(
        &mut b,
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
    );
    b.write_value(
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
        CLSID_STR,
        &RegValue::string(FRIENDLY_NAME),
    )
    .unwrap();

    register_with(&mut b, scope, DLL, PolicyMode::Target).unwrap();
    let j = load_journal_raw(&b, scope).expect("register must persist a journal");
    assert!(
        !j.entries.is_empty(),
        "journal must contain managed entries"
    );
    assert!(
        j.installed(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            CLSID_STR
        )
        .is_some(),
        "Approved must be in the journal after machine register"
    );

    // Association original was already ours at repair time — uninstall restores that
    // (still our CLSID), which is the established Target behavior without Previous.
    unregister_with(&mut b, scope, PolicyMode::Target).unwrap();
    let (_, _, _, assoc, _) = read_all_managed(&b, scope);
    assert_eq!(
        assoc.as_deref(),
        Some(CLSID_STR),
        "without Previous, journal original for association was ours; restore leaves ours"
    );
    assert!(load_journal_raw(&b, scope).is_none());
}
