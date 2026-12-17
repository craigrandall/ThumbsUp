//! Ownership policy engine — single implementation for production and tests.

use super::backend::{ensure_key_path, RegistryBackend};
use super::types::{
    Hive, Journal, JournalLoad, PolicyMode, RegValue, RegistryError, Scope, JOURNAL_VERSION,
};
use crate::clsid::{CLSID_STR, EPUB_EXTENSION, FRIENDLY_NAME, SHELLEX_THUMBNAIL_PROVIDER_KEY};

struct ManagedValue {
    full_path: String,
    name: String,
    desired: RegValue,
    /// Classes hive vs ownership/Approved paths that use the scope root hive.
    hive: Hive,
}

fn managed_values(scope: Scope, clsid_guid: &str, dll_path: &str) -> Vec<ManagedValue> {
    let classes = scope.classes_subkey();
    let ch = scope.classes_hive();
    let mut v = Vec::new();

    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}"),
        name: String::new(),
        desired: RegValue::string(FRIENDLY_NAME),
        hive: ch,
    });
    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}\InprocServer32"),
        name: String::new(),
        desired: RegValue::string(dll_path),
        hive: ch,
    });
    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}\InprocServer32"),
        name: "ThreadingModel".into(),
        desired: RegValue::string("Apartment"),
        hive: ch,
    });
    v.push(ManagedValue {
        full_path: format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}"),
        name: String::new(),
        desired: RegValue::string(clsid_guid),
        hive: ch,
    });
    if scope == Scope::Machine {
        v.push(ManagedValue {
            full_path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved"
                .into(),
            name: clsid_guid.to_string(),
            desired: RegValue::string(FRIENDLY_NAME),
            hive: Hive::Hklm,
        });
    }
    v
}

fn clsid_guid_string() -> String {
    CLSID_STR.to_string()
}

/// Allow-list of paths a journal may legitimately manage for `scope`.
///
/// A syntactically valid journal must not authorize arbitrary registry writes.
fn path_allowed_for_scope(scope: Scope, full_path: &str, name: &str, clsid_guid: &str) -> bool {
    let classes = scope.classes_subkey();
    let clsid_prefix = format!(r"{classes}\CLSID\{clsid_guid}");
    let assoc = format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}");
    let path_l = full_path.to_ascii_lowercase();
    let clsid_l = clsid_prefix.to_ascii_lowercase();
    let assoc_l = assoc.to_ascii_lowercase();

    if path_l == assoc_l || path_l.starts_with(&(assoc_l.clone() + "\\")) {
        return name.is_empty() || name.eq_ignore_ascii_case("");
    }
    if path_l == clsid_l || path_l.starts_with(&(clsid_l + "\\")) {
        return true;
    }
    if scope == Scope::Machine {
        let approved = r"software\microsoft\windows\currentversion\shell extensions\approved";
        if path_l == approved && name.eq_ignore_ascii_case(clsid_guid) {
            return true;
        }
    }
    false
}

fn key_allowed_for_scope(scope: Scope, key: &str, clsid_guid: &str) -> bool {
    let classes = scope.classes_subkey();
    let clsid_prefix = format!(r"{classes}\CLSID\{clsid_guid}");
    let assoc_root = format!(r"{classes}\{EPUB_EXTENSION}");
    let path_l = key.to_ascii_lowercase();
    let clsid_l = clsid_prefix.to_ascii_lowercase();
    let assoc_l = assoc_root.to_ascii_lowercase();
    if path_l == clsid_l || path_l.starts_with(&(clsid_l + "\\")) {
        return true;
    }
    if path_l == assoc_l || path_l.starts_with(&(assoc_l + "\\")) {
        return true;
    }
    if scope == Scope::Machine {
        const APPROVED: &str =
            "software\\microsoft\\windows\\currentversion\\shell extensions\\approved";
        // The leaf itself, or any intermediate key created on the way to it
        // (e.g. SOFTWARE, SOFTWARE\Microsoft) — ensure_key_path records those.
        if path_l == APPROVED || APPROVED.starts_with(&(path_l.clone() + "\\")) {
            return true;
        }
    }
    // Intermediate prefixes under Software\Classes that lead to our trees.
    let classes_l = classes.to_ascii_lowercase();
    path_l == classes_l || path_l == format!(r"{classes_l}\clsid")
}

/// Validate journal managed paths and created keys against the scope allow-list.
pub fn validate_journal(
    scope: Scope,
    journal: &Journal,
    clsid_guid: &str,
) -> Result<(), RegistryError> {
    for e in &journal.entries {
        if !path_allowed_for_scope(scope, &e.full_path, &e.name, clsid_guid) {
            return Err(RegistryError::message(format!(
                "ownership journal path not allow-listed for scope: {}\\{}",
                e.full_path, e.name
            )));
        }
    }
    for k in &journal.created_keys {
        if !key_allowed_for_scope(scope, k, clsid_guid) {
            return Err(RegistryError::message(format!(
                "ownership journal created_key not allow-listed for scope: {k}"
            )));
        }
    }
    Ok(())
}

/// Classify the ownership journal value.
pub fn classify_journal<B: RegistryBackend + ?Sized>(backend: &B, scope: Scope) -> JournalLoad {
    match backend.read_value(scope.ownership_hive(), scope.ownership_path(), "journal") {
        Err(e) => JournalLoad::Unreadable(e),
        Ok(None) => JournalLoad::Missing,
        Ok(Some(raw)) => decode_journal_value(&raw),
    }
}

fn decode_journal_value(raw: &RegValue) -> JournalLoad {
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

    match serde_json::from_str::<Journal>(&json) {
        Ok(j) if j.version == JOURNAL_VERSION => JournalLoad::Valid(j),
        Ok(j) => JournalLoad::UnsupportedVersion { found: j.version },
        Err(_) => JournalLoad::Corrupt,
    }
}

fn save_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
    journal: &Journal,
) -> Result<(), RegistryError> {
    let json = serde_json::to_string(journal)
        .map_err(|e| RegistryError::message(format!("journal serialize: {e}")))?;
    let val = RegValue::string(&json);
    let _ = ensure_key_path(backend, scope.ownership_hive(), scope.ownership_path())?;
    backend.write_value(
        scope.ownership_hive(),
        scope.ownership_path(),
        "journal",
        &val,
    )
}

/// Clear the ownership journal. Propagates delete errors so callers can retain
/// the journal when cleanup is incomplete (R-25).
fn clear_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
) -> Result<(), RegistryError> {
    backend.delete_value(scope.ownership_hive(), scope.ownership_path(), "journal")?;
    match backend.key_is_empty(scope.ownership_hive(), scope.ownership_path()) {
        Ok(true) => {
            // Key empty: best-effort delete of the ownership key itself.
            // Absence after delete is success; other errors propagate.
            match backend.delete_key(scope.ownership_hive(), scope.ownership_path()) {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        }
        Ok(false) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Compat: map read Err → None (matches historical `read_raw`).
fn read_compat<B: RegistryBackend + ?Sized>(
    backend: &B,
    hive: Hive,
    path: &str,
    name: &str,
) -> Result<Option<RegValue>, RegistryError> {
    match backend.read_value(hive, path, name) {
        Ok(v) => Ok(v),
        Err(_) => Ok(None),
    }
}

fn read_policy<B: RegistryBackend + ?Sized>(
    backend: &B,
    mode: PolicyMode,
    hive: Hive,
    path: &str,
    name: &str,
) -> Result<Option<RegValue>, RegistryError> {
    match mode {
        PolicyMode::Compat => read_compat(backend, hive, path, name),
        #[cfg(test)]
        PolicyMode::Target => backend.read_value(hive, path, name),
    }
}

/// Evidence-gated legacy migration into an empty journal.
///
/// Requires: journal missing path already decided by caller; association default
/// currently equals our CLSID; PreviousThumbnailHandler is a foreign non-empty value.
pub fn try_migrate_previous_handler<B: RegistryBackend + ?Sized>(
    backend: &B,
    scope: Scope,
    clsid_guid: &str,
) -> Result<Journal, RegistryError> {
    let mut j = Journal::new();
    let classes = scope.classes_subkey();
    let ch = scope.classes_hive();
    let clsid_path = format!(r"{classes}\CLSID\{clsid_guid}");
    let assoc_path =
        format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}");

    let current_assoc = backend.read_value(ch, &assoc_path, "")?;
    let current_is_ours = current_assoc
        .as_ref()
        .and_then(|v| v.as_string())
        .map(|s| s.eq_ignore_ascii_case(clsid_guid))
        .unwrap_or(false);

    if !current_is_ours {
        // Association is not ours — do not invent an original from PreviousThumbnailHandler.
        return Ok(j);
    }

    let previous = backend
        .read_value(ch, &clsid_path, "PreviousThumbnailHandler")?
        .and_then(|v| v.as_string());

    if let Some(prev) = previous {
        if !prev.is_empty() && !prev.eq_ignore_ascii_case(clsid_guid) {
            j.set_original(&assoc_path, "", Some(RegValue::string(&prev)));
        }
    }
    Ok(j)
}

fn load_journal_for_register<B: RegistryBackend + ?Sized>(
    backend: &B,
    scope: Scope,
    clsid_guid: &str,
    mode: PolicyMode,
) -> Result<Journal, RegistryError> {
    match classify_journal(backend, scope) {
        JournalLoad::Valid(j) => {
            validate_journal(scope, &j, clsid_guid)?;
            Ok(j)
        }
        JournalLoad::Missing => try_migrate_previous_handler(backend, scope, clsid_guid),
        JournalLoad::Corrupt => match mode {
            PolicyMode::Compat => try_migrate_previous_handler(backend, scope, clsid_guid),
            #[cfg(test)]
            PolicyMode::Target => Err(RegistryError::message(
                "ownership journal is corrupt; refusing register mutation",
            )),
        },
        #[cfg(not(test))]
        JournalLoad::UnsupportedVersion { .. } => {
            try_migrate_previous_handler(backend, scope, clsid_guid)
        }
        #[cfg(test)]
        JournalLoad::UnsupportedVersion { found } => match mode {
            PolicyMode::Compat => try_migrate_previous_handler(backend, scope, clsid_guid),
            PolicyMode::Target => Err(RegistryError::message(format!(
                "ownership journal version {found} unsupported; refusing register mutation"
            ))),
        },
        #[cfg(not(test))]
        JournalLoad::Unreadable(_) => try_migrate_previous_handler(backend, scope, clsid_guid),
        #[cfg(test)]
        JournalLoad::Unreadable(e) => match mode {
            PolicyMode::Compat => try_migrate_previous_handler(backend, scope, clsid_guid),
            PolicyMode::Target => Err(e),
        },
    }
}

fn verify_association<B: RegistryBackend + ?Sized>(
    backend: &B,
    scope: Scope,
    expected_clsid: &str,
) -> Result<(), RegistryError> {
    let path = format!(
        r"{}\{}\ShellEx\{}",
        scope.classes_subkey(),
        EPUB_EXTENSION,
        SHELLEX_THUMBNAIL_PROVIDER_KEY
    );
    let got = backend
        .read_value(scope.classes_hive(), &path, "")?
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    if !got.eq_ignore_ascii_case(expected_clsid) {
        return Err(RegistryError::message(format!(
            "Registration verification failed: expected {expected_clsid} at {path}, got {got:?}"
        )));
    }
    Ok(())
}

/// Snapshot originals for managed values without overwriting migration or
/// provisional journal originals (legacy migration + R-24 recovery).
fn snapshot_originals<B: RegistryBackend + ?Sized>(
    backend: &B,
    mode: PolicyMode,
    managed: &[ManagedValue],
    journal: &mut Journal,
) -> Result<(), RegistryError> {
    for m in managed {
        let current = read_policy(backend, mode, m.hive, &m.full_path, &m.name)?;
        if let Some(prev_installed) = journal.installed(&m.full_path, &m.name) {
            // External change since last successful install: retarget original.
            if current.as_ref() != Some(prev_installed) {
                journal.set_original(&m.full_path, &m.name, current.clone());
            }
        } else if journal.has_entry(&m.full_path, &m.name) {
            // Migration or provisional journal already decided the original — keep it.
        } else if current.as_ref() == Some(&m.desired) {
            // Already looks like our install and no journal evidence of a prior
            // value: treat as we-created (original absent). Avoids claiming our
            // own desired bytes as the restoration target after an incomplete op.
            journal.set_original(&m.full_path, &m.name, None);
        } else {
            journal.set_original(&m.full_path, &m.name, current.clone());
        }
    }
    Ok(())
}

/// Register / repair using the shared engine.
pub fn register_with<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
    dll_path: &str,
    mode: PolicyMode,
) -> Result<(), RegistryError> {
    let clsid_guid = clsid_guid_string();
    let managed = managed_values(scope, &clsid_guid, dll_path);
    let mut journal = load_journal_for_register(backend, scope, &clsid_guid, mode)?;

    snapshot_originals(backend, mode, &managed, &mut journal)?;

    // R-24: persist originals *before* mutating managed values so a mid-register
    // failure still leaves a restorable journal for retry + uninstall.
    save_journal(backend, scope, &journal)?;

    let mut created_keys = Vec::new();
    for m in &managed {
        let created = ensure_key_path(backend, m.hive, &m.full_path)?;
        for k in created {
            if !created_keys.contains(&k) {
                created_keys.push(k);
            }
        }
        backend.write_value(m.hive, &m.full_path, &m.name, &m.desired)?;
        journal.set_installed(&m.full_path, &m.name, Some(m.desired.clone()));
        journal.set_we_created_value(
            &m.full_path,
            &m.name,
            journal.original(&m.full_path, &m.name).is_none(),
        );
    }

    for k in created_keys {
        if !journal.created_keys.contains(&k) {
            journal.created_keys.push(k);
        }
    }

    verify_association(backend, scope, &clsid_guid)?;
    save_journal(backend, scope, &journal)?;
    Ok(())
}

/// Historical best-effort cleanup. **Compat only.** Unsafe for foreign handlers.
fn legacy_unregister<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
    clsid_guid: &str,
) -> Result<(), RegistryError> {
    let classes = scope.classes_subkey();
    let ch = scope.classes_hive();
    let clsid_path = format!(r"{classes}\CLSID\{clsid_guid}");
    let assoc_path =
        format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}");

    if let Ok(Some(prev)) = backend.read_value(ch, &clsid_path, "PreviousThumbnailHandler") {
        if let Some(s) = prev.as_string() {
            if !s.is_empty() {
                let _ = backend.write_value(ch, &assoc_path, "", &RegValue::string(&s));
            }
        }
    } else {
        let _ = backend.delete_value(ch, &assoc_path, "");
    }

    let _ = backend.delete_key(ch, &format!(r"{clsid_path}\InprocServer32"));
    let _ = backend.delete_key(ch, &clsid_path);

    if scope == Scope::Machine {
        let _ = backend.delete_value(
            Hive::Hklm,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            clsid_guid,
        );
    }
    Ok(())
}

fn hive_for_managed_path(scope: Scope, full_path: &str) -> Hive {
    if full_path
        .to_ascii_lowercase()
        .starts_with(r"software\microsoft\")
    {
        Hive::Hklm
    } else {
        scope.classes_hive()
    }
}

/// Unregister using the shared engine.
pub fn unregister_with<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
    mode: PolicyMode,
) -> Result<(), RegistryError> {
    let clsid_guid = clsid_guid_string();

    let journal = match classify_journal(backend, scope) {
        JournalLoad::Valid(j) => {
            validate_journal(scope, &j, &clsid_guid)?;
            j
        }
        JournalLoad::Missing => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            #[cfg(test)]
            PolicyMode::Target => {
                // Safe path: evidence-gated migrate then policy, or no-op.
                let j = try_migrate_previous_handler(backend, scope, &clsid_guid)?;
                if j.entries.is_empty() && j.created_keys.is_empty() {
                    return Ok(());
                }
                validate_journal(scope, &j, &clsid_guid)?;
                j
            }
        },
        JournalLoad::Corrupt => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            #[cfg(test)]
            PolicyMode::Target => {
                return Err(RegistryError::message(
                    "ownership journal corrupt; refusing unregister mutation",
                ))
            }
        },
        #[cfg(not(test))]
        JournalLoad::UnsupportedVersion { .. } => {
            return legacy_unregister(backend, scope, &clsid_guid);
        }
        #[cfg(test)]
        JournalLoad::UnsupportedVersion { found } => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            PolicyMode::Target => {
                return Err(RegistryError::message(format!(
                    "ownership journal version {found} unsupported; refusing unregister mutation"
                )))
            }
        },
        #[cfg(not(test))]
        JournalLoad::Unreadable(_) => {
            return legacy_unregister(backend, scope, &clsid_guid);
        }
        #[cfg(test)]
        JournalLoad::Unreadable(e) => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            PolicyMode::Target => return Err(e),
        },
    };

    // Matching rule: restore/delete only when the live value still equals the
    // journal's installed snapshot. R-24 recovery relies on retry-register to
    // finish writing `installed` after a provisional originals-only save.
    let paths = journal.all_managed_paths();
    for (full_path, name) in paths.into_iter().rev() {
        let hive = hive_for_managed_path(scope, &full_path);
        let current = read_policy(backend, mode, hive, &full_path, &name)?;
        let installed = journal.installed(&full_path, &name);

        if current.as_ref() == installed {
            match journal.original(&full_path, &name) {
                Some(orig) => {
                    backend.write_value(hive, &full_path, &name, orig)?;
                }
                None => {
                    // Required delete: propagate errors (R-25).
                    backend.delete_value(hive, &full_path, &name)?;
                }
            }
        }
    }

    let mut keys = journal.created_keys.clone();
    keys.sort_by_key(|a| std::cmp::Reverse(a.len()));
    for key in keys {
        let hive = hive_for_managed_path(scope, &key);
        if backend.key_is_empty(hive, &key)? {
            // Empty-key cleanup: propagate failure so journal is retained (R-25).
            backend.delete_key(hive, &key)?;
        }
    }

    // Only clear the journal after successful cleanup (R-25).
    clear_journal(backend, scope)?;
    Ok(())
}
