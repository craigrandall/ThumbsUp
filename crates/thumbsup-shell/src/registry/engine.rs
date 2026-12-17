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

fn clear_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
) -> Result<(), RegistryError> {
    let _ = backend.delete_value(scope.ownership_hive(), scope.ownership_path(), "journal");
    if backend.key_is_empty(scope.ownership_hive(), scope.ownership_path())? {
        let _ = backend.delete_key(scope.ownership_hive(), scope.ownership_path());
    }
    Ok(())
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
        JournalLoad::Valid(j) => Ok(j),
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

    for m in &managed {
        let current = read_policy(backend, mode, m.hive, &m.full_path, &m.name)?;
        if let Some(prev_installed) = journal.installed(&m.full_path, &m.name) {
            if current.as_ref() != Some(prev_installed) {
                journal.set_original(&m.full_path, &m.name, current.clone());
            }
        } else {
            journal.set_original(&m.full_path, &m.name, current.clone());
        }
    }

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

/// Unregister using the shared engine.
pub fn unregister_with<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
    mode: PolicyMode,
) -> Result<(), RegistryError> {
    let clsid_guid = clsid_guid_string();

    let journal = match classify_journal(backend, scope) {
        JournalLoad::Valid(j) => j,
        JournalLoad::Missing => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            #[cfg(test)]
            PolicyMode::Target => {
                // Safe path: evidence-gated migrate then policy, or no-op.
                let j = try_migrate_previous_handler(backend, scope, &clsid_guid)?;
                if j.entries.is_empty() && j.created_keys.is_empty() {
                    return Ok(());
                }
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

    let paths = journal.all_managed_paths();
    for (full_path, name) in paths.into_iter().rev() {
        // Hive: ownership paths are rare in entries; managed values use classes or Approved.
        let hive = if full_path.starts_with("SOFTWARE\\Microsoft\\") {
            Hive::Hklm
        } else {
            scope.classes_hive()
        };
        let current = read_policy(backend, mode, hive, &full_path, &name)?;
        let installed = journal.installed(&full_path, &name);

        if current.as_ref() == installed {
            match journal.original(&full_path, &name) {
                Some(orig) => {
                    backend.write_value(hive, &full_path, &name, orig)?;
                }
                None => {
                    let _ = backend.delete_value(hive, &full_path, &name);
                }
            }
        }
    }

    let mut keys = journal.created_keys.clone();
    keys.sort_by_key(|a| std::cmp::Reverse(a.len()));
    for key in keys {
        let hive = if key.starts_with("SOFTWARE\\Microsoft\\") {
            Hive::Hklm
        } else {
            scope.classes_hive()
        };
        if backend.key_is_empty(hive, &key)? {
            let _ = backend.delete_key(hive, &key);
        }
    }

    clear_journal(backend, scope)?;
    Ok(())
}
