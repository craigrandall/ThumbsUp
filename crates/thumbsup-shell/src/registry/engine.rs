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

/// Exact (path, name) pairs the engine manages for `scope` + clsid + dll.
/// Used for journal validation — no subtree wildcard.
fn managed_path_name_set(scope: Scope, clsid_guid: &str, dll_path: &str) -> Vec<(String, String)> {
    managed_values(scope, clsid_guid, dll_path)
        .into_iter()
        .map(|m| (m.full_path, m.name))
        .collect()
}

/// Exact intermediate key prefixes that `ensure_key_path` may create for the
/// managed paths of this scope. No descendant keys beyond those prefixes.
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

/// Validate journal managed paths and created keys against the *exact* set
/// derived from `managed_values` for the selected scope (no subtree allow-list).
pub fn validate_journal(
    scope: Scope,
    journal: &Journal,
    clsid_guid: &str,
) -> Result<(), RegistryError> {
    // dll_path is only used to build the managed set shape; the path/name pairs
    // do not depend on the concrete dll string for validation purposes.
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

/// Clear the ownership journal value. Propagates delete errors so callers can
/// retain the journal when managed cleanup is incomplete (R-25).
///
/// After the journal value is successfully deleted, removal of the now-empty
/// ownership key is best-effort only: a failure there must not turn a successful
/// uninstall into an error.
fn clear_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    scope: Scope,
) -> Result<(), RegistryError> {
    backend.delete_value(scope.ownership_hive(), scope.ownership_path(), "journal")?;
    // Best-effort empty-key cleanup of the ownership key itself.
    if let Ok(true) = backend.key_is_empty(scope.ownership_hive(), scope.ownership_path()) {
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
            // original = foreign previous; installed = current (ours) so the
            // ordinary current==installed matching rule restores on unregister.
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

/// Snapshot originals for managed values without overwriting migration or
/// provisional journal originals (legacy migration + R-24 recovery).
///
/// When there is no prior entry and the live value already equals `desired`,
/// record `original = Some(desired)` (pre-existing same value). Without journal
/// evidence we must not treat that value as created-by-us; an interrupted
/// register + unregister must leave it intact (restore is a no-op write of the
/// same bytes) rather than delete it.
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
            // Pre-existing value already equals desired: record it as the original
            // so uninstall restores the same bytes (no delete of foreign content).
            journal.set_original(&m.full_path, &m.name, current.clone());
        } else {
            journal.set_original(&m.full_path, &m.name, current.clone());
        }
    }
    Ok(())
}

/// Register / repair using the shared engine.
///
/// Sequence (R-24 provisional-installed model):
/// 1. Load / migrate journal
/// 2. Snapshot originals
/// 3. Record *intended* installed = desired for every managed entry
/// 4. Ensure key paths; collect created_keys into the journal
/// 5. Persist provisional journal (originals + intended installed + created_keys)
///    — `installed` here is the expected ThumbsUp value, **not** proof the write
///      has already occurred
/// 6. Write managed values
/// 7. Verify association
/// 8. Final journal save
///
/// Created-key policy (conservative): keys created after the last persisted
/// journal and before the next successful save are unowned. Retry never infers
/// ownership solely from a key's current existence. Unrecorded keys may remain.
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

    // Intended installed values go into the provisional journal before any write.
    for m in &managed {
        journal.set_installed(&m.full_path, &m.name, Some(m.desired.clone()));
        journal.set_we_created_value(
            &m.full_path,
            &m.name,
            journal.original(&m.full_path, &m.name).is_none(),
        );
    }

    // Ensure keys and record created_keys before the provisional save so a
    // crash after this point still owns the keys we just created.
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

    // Provisional save: originals + intended installed + created_keys.
    // Window remaining: only the ensure_key_path loop itself (keys created,
    // process dies before this save). Those unrecorded keys stay unowned.
    save_journal(backend, scope, &journal)?;

    // Now write managed values. Interrupt here leaves provisional journal with
    // intended installed; unregister uses current == installed to restore.
    for m in &managed {
        backend.write_value(m.hive, &m.full_path, &m.name, &m.desired)?;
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
///
/// Matching rule (sole rule for both completed and interrupted registration):
/// restore or delete only when `current == installed`. The provisional journal
/// records intended `installed` before any managed write, so an interrupted
/// registration still restores correctly under this rule.
///
/// Journal deletion occurs only after all required managed-value restoration
/// and empty-key cleanup succeed.
///
/// Target + missing journal: evidence-gated migrate only. A missing journal is
/// never treated as proof of a legacy installation that authorizes deletion of
/// unrecorded keys.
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
                // Safe path: evidence-gated migrate then policy, or no-op.
                // Missing journal is not proof of a legacy install; unrecorded
                // keys are never claimed or deleted here.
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

    // Matching rule: restore/delete only when live value equals journal's
    // installed snapshot (intended or final).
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
        // else: external change or never written — leave unchanged.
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

    // Journal deletion only after all required managed-value restoration and
    // recorded-key cleanup succeed.
    clear_journal(backend, scope)?;
    Ok(())
}
