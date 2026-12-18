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

fn managed_path_name_set(scope: Scope, clsid_guid: &str, dll_path: &str) -> Vec<(String, String)> {
    managed_values(scope, clsid_guid, dll_path)
        .into_iter()
        .map(|m| (m.full_path, m.name))
        .collect()
}

fn allowed_created_key_prefixes(scope: Scope, clsid_guid: &str, dll_path: &str) -> Vec<String> {
    let mut prefixes = Vec::new();
    for m in managed_values(scope, clsid_guid, dll_path) {
        let mut acc = String::new();
        for seg in m.full_path.split('\\').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('\\');
            }
            acc.push_str(seg);
            if !prefixes
                .iter()
                .any(|p: &String| p.eq_ignore_ascii_case(&acc))
            {
                prefixes.push(acc.clone());
            }
        }
    }
    prefixes
}

fn path_name_allowed(allowed: &[(String, String)], full_path: &str, name: &str) -> bool {
    allowed
        .iter()
        .any(|(p, n)| p.eq_ignore_ascii_case(full_path) && n.eq_ignore_ascii_case(name))
}

fn key_prefix_allowed(prefixes: &[String], key: &str) -> bool {
    prefixes.iter().any(|p| p.eq_ignore_ascii_case(key))
}

/// Allow-list from `managed_values`; rejects case-insensitive duplicate entries/created_keys.
pub fn validate_journal(
    scope: Scope,
    journal: &Journal,
    clsid_guid: &str,
) -> Result<(), RegistryError> {
    let dll_placeholder = "";
    let allowed = managed_path_name_set(scope, clsid_guid, dll_placeholder);
    let key_prefixes = allowed_created_key_prefixes(scope, clsid_guid, dll_placeholder);

    for e in &journal.entries {
        if !path_name_allowed(&allowed, &e.full_path, &e.name) {
            return Err(RegistryError::message(format!(
                "ownership journal path not allow-listed for scope: {}\\{}",
                e.full_path, e.name
            )));
        }
    }
    for k in &journal.created_keys {
        if !key_prefix_allowed(&key_prefixes, k) {
            return Err(RegistryError::message(format!(
                "ownership journal created_key not allow-listed for scope: {k}"
            )));
        }
    }

    {
        let mut seen: Vec<(&str, &str, usize)> = Vec::new();
        for (i, e) in journal.entries.iter().enumerate() {
            if let Some((_, _, prev_i)) = seen.iter().find(|(p, n, _)| {
                p.eq_ignore_ascii_case(&e.full_path) && n.eq_ignore_ascii_case(&e.name)
            }) {
                let prev = &journal.entries[*prev_i];
                let contradictory = prev.original != e.original
                    || prev.installed != e.installed
                    || prev.we_created_value != e.we_created_value;
                return Err(RegistryError::message(format!(
                    "ownership journal duplicate entry (case-insensitive) for {}\\{}{}",
                    e.full_path,
                    e.name,
                    if contradictory {
                        " with contradictory fields"
                    } else {
                        ""
                    }
                )));
            }
            seen.push((&e.full_path, &e.name, i));
        }
    }
    {
        let mut seen_keys: Vec<&str> = Vec::new();
        for k in &journal.created_keys {
            if seen_keys.iter().any(|p| p.eq_ignore_ascii_case(k)) {
                return Err(RegistryError::message(format!(
                    "ownership journal duplicate created_key (case-insensitive): {k}"
                )));
            }
            seen_keys.push(k);
        }
    }

    Ok(())
}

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

/// Journal value delete is required; empty ownership-key delete is best-effort only.
fn clear_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
) -> Result<(), RegistryError> {
    backend.delete_value(scope.ownership_hive(), scope.ownership_path(), "journal")?;
    if let Ok(true) = backend.key_is_empty(scope.ownership_hive(), scope.ownership_path()) {
        let _ = backend.delete_key(scope.ownership_hive(), scope.ownership_path());
    }
    Ok(())
}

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
        PolicyMode::Target => backend.read_value(hive, path, name),
    }
}

/// Migrate only when association is still ours and PreviousThumbnailHandler is foreign.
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
        return Ok(j);
    }

    let previous = backend
        .read_value(ch, &clsid_path, "PreviousThumbnailHandler")?
        .and_then(|v| v.as_string());

    if let Some(prev) = previous {
        if !prev.is_empty() && !prev.eq_ignore_ascii_case(clsid_guid) {
            j.set_original(&assoc_path, "", Some(RegValue::string(&prev)));
            if let Some(cur) = current_assoc {
                j.set_installed(&assoc_path, "", Some(cur));
            }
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
            PolicyMode::Target => Err(RegistryError::message(
                "ownership journal is corrupt; refusing register mutation",
            )),
        },
        JournalLoad::UnsupportedVersion { found } => match mode {
            PolicyMode::Compat => try_migrate_previous_handler(backend, scope, clsid_guid),
            PolicyMode::Target => Err(RegistryError::message(format!(
                "ownership journal version {found} unsupported; refusing register mutation"
            ))),
        },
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

/// Pre-existing value equal to `desired` is recorded as original (not created-by-us).
fn snapshot_originals<B: RegistryBackend + ?Sized>(
    backend: &B,
    mode: PolicyMode,
    managed: &[ManagedValue],
    journal: &mut Journal,
) -> Result<(), RegistryError> {
    for m in managed {
        let current = read_policy(backend, mode, m.hive, &m.full_path, &m.name)?;
        if let Some(prev_installed) = journal.installed(&m.full_path, &m.name) {
            if current.as_ref() != Some(prev_installed) {
                journal.set_original(&m.full_path, &m.name, current.clone());
            }
        } else if journal.has_entry(&m.full_path, &m.name) {
        } else {
            journal.set_original(&m.full_path, &m.name, current.clone());
        }
    }
    Ok(())
}

/// Provisional journal records intended `installed` before managed writes.
/// Unrecorded keys are unowned; never inferred from key existence on retry.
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

    for m in &managed {
        journal.set_installed(&m.full_path, &m.name, Some(m.desired.clone()));
        journal.set_we_created_value(
            &m.full_path,
            &m.name,
            journal.original(&m.full_path, &m.name).is_none(),
        );
    }

    let mut created_keys = Vec::new();
    for m in &managed {
        let created = ensure_key_path(backend, m.hive, &m.full_path)?;
        for k in created {
            if !created_keys.contains(&k) {
                created_keys.push(k);
            }
        }
    }
    for k in created_keys {
        if !journal.created_keys.contains(&k) {
            journal.created_keys.push(k);
        }
    }

    save_journal(backend, scope, &journal)?;

    for m in &managed {
        backend.write_value(m.hive, &m.full_path, &m.name, &m.desired)?;
    }

    verify_association(backend, scope, &clsid_guid)?;
    save_journal(backend, scope, &journal)?;
    Ok(())
}

/// Compat-only best-effort cleanup; unsafe for foreign handlers.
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

/// Restore/delete only when `current == installed`. Clear journal only after successful cleanup.
/// Target + missing journal: evidence-gated migrate only (not legacy cleanup).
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
            PolicyMode::Target => {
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
            PolicyMode::Target => {
                return Err(RegistryError::message(
                    "ownership journal corrupt; refusing unregister mutation",
                ))
            }
        },
        JournalLoad::UnsupportedVersion { found } => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            PolicyMode::Target => {
                return Err(RegistryError::message(format!(
                    "ownership journal version {found} unsupported; refusing unregister mutation"
                )))
            }
        },
        JournalLoad::Unreadable(e) => match mode {
            PolicyMode::Compat => return legacy_unregister(backend, scope, &clsid_guid),
            PolicyMode::Target => return Err(e),
        },
    };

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
            backend.delete_key(hive, &key)?;
        }
    }

    clear_journal(backend, scope)?;
    Ok(())
}
