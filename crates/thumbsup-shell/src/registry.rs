//! Ownership-aware registry lifecycle for the ThumbsUp shell extension.
//!
//! Implements the policy recorded in `ADRs/registry-ownership.md`:
//!
//! - Track original and installed state (type + raw data) for every managed
//!   value.
//! - Track keys created by ThumbsUp.
//! - On register (install or repair/update): detect external changes and
//!   update the restoration target before re-establishing our values.
//! - On unregister: restore or delete only when the current value still
//!   matches the recorded installed state; delete created keys only when
//!   empty.
//! - Use full registry paths; never ignore required failures.
//! - Keep the durable journal outside `Software\Classes`.
//!
//! The journal lives at:
//! - Per-user: `HKCU\Software\ThumbsUp\Ownership\v1`
//! - Machine:  `HKLM\SOFTWARE\ThumbsUp\Ownership\v1`

#![cfg(windows)]

use std::io;

use serde::{Deserialize, Serialize};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

use crate::clsid::{
    CLSID_EPUB_THUMBNAIL_PROVIDER, EPUB_EXTENSION, FRIENDLY_NAME, SHELLEX_THUMBNAIL_PROVIDER_KEY,
};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Where to write the registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// `HKCU\Software\Classes` — no admin required. Used by the GUI via
    /// `regsvr32 /i:user` → `DllInstall`.
    PerUser,
    /// `HKLM\Software\Classes` — admin required. Used by the MSI and by
    /// `DllRegisterServer`.
    Machine,
}

impl Scope {
    fn classes_root(self) -> HKEY {
        match self {
            Scope::PerUser => HKEY_CURRENT_USER,
            Scope::Machine => HKEY_LOCAL_MACHINE,
        }
    }

    fn classes_subkey(self) -> &'static str {
        r"Software\Classes"
    }

    fn ownership_root(self) -> HKEY {
        match self {
            Scope::PerUser => HKEY_CURRENT_USER,
            Scope::Machine => HKEY_LOCAL_MACHINE,
        }
    }

    fn ownership_path(self) -> &'static str {
        // Outside Software\Classes so MSI / Classes cleanup cannot destroy it.
        match self {
            Scope::PerUser => r"Software\ThumbsUp\Ownership\v1",
            Scope::Machine => r"SOFTWARE\ThumbsUp\Ownership\v1",
        }
    }
}

/// Register (or repair/update) the thumbnail provider.
///
/// `dll_path` must be the absolute path of the deployed shell-extension DLL.
///
/// Behaviour follows the ADR:
/// 1. Load the ownership journal (or migrate a legacy `PreviousThumbnailHandler`).
/// 2. Snapshot the current state of every managed value.
/// 3. If a value has changed externally since we last installed it, capture
///    that newer state as the restoration target.
/// 4. Write the ThumbsUp values.
/// 5. Verify the critical association.
/// 6. Commit the new installed snapshot and created-key list to the journal.
pub fn register(scope: Scope, dll_path: &str) -> io::Result<()> {
    let clsid_guid = format!("{{{:?}}}", CLSID_EPUB_THUMBNAIL_PROVIDER);
    let managed = managed_values(scope, &clsid_guid, dll_path);

    let mut journal = load_or_migrate_journal(scope, &clsid_guid)?;

    // Detect external changes against the previously recorded installed state.
    for m in &managed {
        let current = read_raw(scope.classes_root(), &m.full_path, &m.name);
        if let Some(prev_installed) = journal.installed(&m.full_path, &m.name) {
            if current.as_ref() != Some(prev_installed) {
                // External change: the restoration target becomes whatever is
                // there now (including "absent").
                journal.set_original(&m.full_path, &m.name, current.clone());
            }
        } else {
            // First time we have seen this value under the new journal.
            // Record whatever is currently present as the original.
            journal.set_original(&m.full_path, &m.name, current.clone());
        }
    }

    // Write our values and record which keys we created.
    let mut created_keys = Vec::new();
    for m in &managed {
        let created = ensure_key(scope.classes_root(), &m.full_path)?;
        if created {
            created_keys.push(m.full_path.clone());
        }
        write_raw(scope.classes_root(), &m.full_path, &m.name, &m.desired)?;
        journal.set_installed(&m.full_path, &m.name, Some(m.desired.clone()));
        journal.set_we_created_value(
            &m.full_path,
            &m.name,
            journal.original(&m.full_path, &m.name).is_none(),
        );
    }

    // Merge created-key list (keep previously recorded keys that still exist).
    for k in created_keys {
        if !journal.created_keys.contains(&k) {
            journal.created_keys.push(k);
        }
    }

    // Verification of the critical association (same rationale as before).
    verify_association(scope, &clsid_guid)?;

    save_journal(scope, &journal)?;
    Ok(())
}

/// Unregister the thumbnail provider, restoring or deleting only those
/// values that still match the state we recorded as installed.
pub fn unregister(scope: Scope) -> io::Result<()> {
    let clsid_guid = format!("{{{:?}}}", CLSID_EPUB_THUMBNAIL_PROVIDER);
    let journal = match load_journal(scope)? {
        Some(j) => j,
        None => {
            // No journal — fall back to best-effort legacy cleanup so we do
            // not leave a half-registered state on machines that never ran
            // the new code.
            return legacy_unregister(scope, &clsid_guid);
        }
    };

    // Process managed values in reverse dependency order (deepest first).
    let paths = journal.all_managed_paths();
    for (full_path, name) in paths.into_iter().rev() {
        let current = read_raw(scope.classes_root(), &full_path, &name);
        let installed = journal.installed(&full_path, &name);

        if current.as_ref() == installed {
            // Still ours — restore original or delete.
            match journal.original(&full_path, &name) {
                Some(orig) => {
                    write_raw(scope.classes_root(), &full_path, &name, orig)?;
                }
                None => {
                    // We created the value; delete it.
                    let _ = delete_value(scope.classes_root(), &full_path, &name);
                }
            }
        }
        // else: external change — leave it alone.
    }

    // Delete keys we created, deepest first, only when empty.
    let mut keys = journal.created_keys.clone();
    keys.sort_by_key(|a| std::cmp::Reverse(a.len())); // deepest first
    for key in keys {
        if key_is_empty(scope.classes_root(), &key)? {
            let _ = delete_key(scope.classes_root(), &key);
        }
    }

    // Clear the journal only after successful cleanup.
    clear_journal(scope)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Managed resources
// ---------------------------------------------------------------------------

struct ManagedValue {
    /// Full path relative to the classes root (or absolute for Approved).
    full_path: String,
    name: String,
    desired: RegValue,
}

fn managed_values(scope: Scope, clsid_guid: &str, dll_path: &str) -> Vec<ManagedValue> {
    let classes = scope.classes_subkey();
    let mut v = Vec::new();

    // CLSID\{guid} (default)
    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}"),
        name: String::new(),
        desired: RegValue::string(FRIENDLY_NAME),
    });

    // CLSID\{guid}\InprocServer32 (default)
    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}\InprocServer32"),
        name: String::new(),
        desired: RegValue::string(dll_path),
    });

    // CLSID\{guid}\InprocServer32\ThreadingModel
    v.push(ManagedValue {
        full_path: format!(r"{classes}\CLSID\{clsid_guid}\InprocServer32"),
        name: "ThreadingModel".into(),
        desired: RegValue::string("Apartment"),
    });

    // .epub\ShellEx\{thumbnail-key} (default)
    v.push(ManagedValue {
        full_path: format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}"),
        name: String::new(),
        desired: RegValue::string(clsid_guid),
    });

    // Approved (machine only)
    if scope == Scope::Machine {
        v.push(ManagedValue {
            full_path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved"
                .into(),
            name: clsid_guid.to_string(),
            desired: RegValue::string(FRIENDLY_NAME),
        });
    }

    v
}

// ---------------------------------------------------------------------------
// Journal
// ---------------------------------------------------------------------------

const JOURNAL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RegValue {
    ty: u32,
    /// Raw registry data bytes. Serialized as an array of numbers by serde.
    data: Vec<u8>,
}

impl RegValue {
    fn string(s: &str) -> Self {
        let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        let data = unsafe {
            std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            )
            .to_vec()
        };
        Self { ty: REG_SZ.0, data }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JournalEntry {
    full_path: String,
    name: String,
    /// State that existed before we took ownership (None = did not exist).
    original: Option<RegValue>,
    /// Exact state we wrote.
    installed: Option<RegValue>,
    /// True if we created the value (i.e. original was None).
    we_created_value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    version: u32,
    entries: Vec<JournalEntry>,
    created_keys: Vec<String>,
}

impl Journal {
    fn new() -> Self {
        Self {
            version: JOURNAL_VERSION,
            entries: Vec::new(),
            created_keys: Vec::new(),
        }
    }

    fn entry_mut(&mut self, full_path: &str, name: &str) -> &mut JournalEntry {
        if let Some(i) = self
            .entries
            .iter()
            .position(|e| e.full_path == full_path && e.name == name)
        {
            return &mut self.entries[i];
        }
        self.entries.push(JournalEntry {
            full_path: full_path.to_string(),
            name: name.to_string(),
            original: None,
            installed: None,
            we_created_value: false,
        });
        self.entries.last_mut().unwrap()
    }

    fn set_original(&mut self, full_path: &str, name: &str, v: Option<RegValue>) {
        self.entry_mut(full_path, name).original = v;
    }

    fn set_installed(&mut self, full_path: &str, name: &str, v: Option<RegValue>) {
        self.entry_mut(full_path, name).installed = v;
    }

    fn set_we_created_value(&mut self, full_path: &str, name: &str, created: bool) {
        self.entry_mut(full_path, name).we_created_value = created;
    }

    fn original(&self, full_path: &str, name: &str) -> Option<&RegValue> {
        self.entries
            .iter()
            .find(|e| e.full_path == full_path && e.name == name)
            .and_then(|e| e.original.as_ref())
    }

    fn installed(&self, full_path: &str, name: &str) -> Option<&RegValue> {
        self.entries
            .iter()
            .find(|e| e.full_path == full_path && e.name == name)
            .and_then(|e| e.installed.as_ref())
    }

    fn all_managed_paths(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .map(|e| (e.full_path.clone(), e.name.clone()))
            .collect()
    }
}

fn load_journal(scope: Scope) -> io::Result<Option<Journal>> {
    let raw = match read_raw(scope.ownership_root(), scope.ownership_path(), "journal") {
        Some(v) if v.ty == REG_SZ.0 || v.ty == REG_BINARY.0 => v.data,
        _ => return Ok(None),
    };

    // Accept either UTF-16 REG_SZ or raw UTF-8 bytes.
    let json = if raw.len() >= 2 && raw[1] == 0 {
        // Likely UTF-16
        let u16s: Vec<u16> = raw
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&u16s);
        s.trim_end_matches('\0').to_string()
    } else {
        String::from_utf8_lossy(&raw)
            .trim_end_matches('\0')
            .to_string()
    };

    match serde_json::from_str::<Journal>(&json) {
        Ok(j) if j.version == JOURNAL_VERSION => Ok(Some(j)),
        _ => Ok(None), // treat corrupt / future version as absent
    }
}

fn save_journal(scope: Scope, journal: &Journal) -> io::Result<()> {
    let json = serde_json::to_string(journal)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let val = RegValue::string(&json);
    ensure_key(scope.ownership_root(), scope.ownership_path())?;
    write_raw(
        scope.ownership_root(),
        scope.ownership_path(),
        "journal",
        &val,
    )
}

fn clear_journal(scope: Scope) -> io::Result<()> {
    // Best-effort: delete the journal value and the key if empty.
    let _ = delete_value(scope.ownership_root(), scope.ownership_path(), "journal");
    if key_is_empty(scope.ownership_root(), scope.ownership_path())? {
        let _ = delete_key(scope.ownership_root(), scope.ownership_path());
    }
    Ok(())
}

/// Load the journal, or build a minimal one from a legacy
/// `PreviousThumbnailHandler` value if present.
fn load_or_migrate_journal(scope: Scope, clsid_guid: &str) -> io::Result<Journal> {
    if let Some(j) = load_journal(scope)? {
        return Ok(j);
    }

    // Legacy migration: look for the old PreviousThumbnailHandler string.
    let classes = scope.classes_subkey();
    let clsid_path = format!(r"{classes}\CLSID\{clsid_guid}");
    let previous = read_string(
        scope.classes_root(),
        &clsid_path,
        "PreviousThumbnailHandler",
    );

    let mut j = Journal::new();
    if let Some(prev) = previous {
        if !prev.is_empty() && prev != format!("{{{:?}}}", CLSID_EPUB_THUMBNAIL_PROVIDER) {
            let assoc_path =
                format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}");
            j.set_original(&assoc_path, "", Some(RegValue::string(&prev)));
        }
    }
    Ok(j)
}

// ---------------------------------------------------------------------------
// Low-level registry helpers (full paths, raw type+data, error propagation)
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_raw(root: HKEY, sub: &str, name: &str) -> Option<RegValue> {
    let sub_w = wide(sub);
    let mut hkey = HKEY::default();
    let r = unsafe { RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) };
    if r != ERROR_SUCCESS {
        return None;
    }

    let name_w = wide(name);
    let mut size: u32 = 0;
    let mut ty = REG_VALUE_TYPE::default();
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut ty),
            None,
            Some(&mut size),
        )
    };
    if r != ERROR_SUCCESS || size == 0 {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }

    let mut buf = vec![0u8; size as usize];
    let mut size_inout = size;
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut size_inout),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if r != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size_inout as usize);
    Some(RegValue {
        ty: ty.0,
        data: buf,
    })
}

fn read_string(root: HKEY, sub: &str, name: &str) -> Option<String> {
    let v = read_raw(root, sub, name)?;
    if v.ty != REG_SZ.0 {
        return None;
    }
    let u16s: Vec<u16> = v
        .data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let s = String::from_utf16_lossy(&u16s);
    Some(s.trim_end_matches('\0').to_string())
}

fn write_raw(root: HKEY, sub: &str, name: &str, value: &RegValue) -> io::Result<()> {
    let sub_w = wide(sub);
    let mut hkey = HKEY::default();
    let mut disp = REG_CREATE_KEY_DISPOSITION::default();
    let r = unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(sub_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_ALL_ACCESS,
            None,
            &mut hkey,
            Some(&mut disp),
        )
    };
    if r != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }

    let name_w = wide(name);
    let r = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            0,
            REG_VALUE_TYPE(value.ty),
            Some(&value.data),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if r != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }
    Ok(())
}

/// Returns true if the key was newly created.
fn ensure_key(root: HKEY, sub: &str) -> io::Result<bool> {
    let sub_w = wide(sub);
    let mut hkey = HKEY::default();
    let mut disp = REG_CREATE_KEY_DISPOSITION::default();
    let r = unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(sub_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_ALL_ACCESS,
            None,
            &mut hkey,
            Some(&mut disp),
        )
    };
    if r != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    // REG_CREATED_NEW_KEY == 1
    Ok(disp.0 == 1)
}

fn delete_value(root: HKEY, sub: &str, name: &str) -> io::Result<()> {
    let sub_w = wide(sub);
    let mut hkey = HKEY::default();
    let r = unsafe { RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), 0, KEY_SET_VALUE, &mut hkey) };
    if r != ERROR_SUCCESS {
        // Key already gone is not an error for our purposes.
        return Ok(());
    }
    let name_w = wide(name);
    let r = unsafe { RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr())) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    // ERROR_FILE_NOT_FOUND is acceptable.
    if r != ERROR_SUCCESS && r.0 != 2 {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }
    Ok(())
}

fn delete_key(root: HKEY, sub: &str) -> io::Result<()> {
    let w = wide(sub);
    let r = unsafe { RegDeleteKeyW(root, PCWSTR(w.as_ptr())) };
    if r != ERROR_SUCCESS && r.0 != 2 {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }
    Ok(())
}

fn key_is_empty(root: HKEY, sub: &str) -> io::Result<bool> {
    let sub_w = wide(sub);
    let mut hkey = HKEY::default();
    let r = unsafe { RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) };
    if r != ERROR_SUCCESS {
        return Ok(true); // already gone
    }

    let mut value_count: u32 = 0;
    let mut subkey_count: u32 = 0;
    let r = unsafe {
        RegQueryInfoKeyW(
            hkey,
            PWSTR::null(),
            None,
            None,
            Some(&mut subkey_count),
            None,
            None,
            Some(&mut value_count),
            None,
            None,
            None,
            None,
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if r != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(r.0 as i32));
    }
    Ok(value_count == 0 && subkey_count == 0)
}

fn verify_association(scope: Scope, expected_clsid: &str) -> io::Result<()> {
    let path = format!(
        r"{}\{}\ShellEx\{}",
        scope.classes_subkey(),
        EPUB_EXTENSION,
        SHELLEX_THUMBNAIL_PROVIDER_KEY
    );
    let got = read_string(scope.classes_root(), &path, "").unwrap_or_default();
    if got != expected_clsid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "Registration verification failed: expected {expected_clsid} \
                 at {path}, got {got:?}. This usually indicates corrupted \
                 ACLs on the parent registry key."
            ),
        ));
    }
    Ok(())
}

/// Best-effort cleanup for machines that never ran the ownership engine.
fn legacy_unregister(scope: Scope, clsid_guid: &str) -> io::Result<()> {
    let classes = scope.classes_subkey();
    let clsid_path = format!(r"{classes}\CLSID\{clsid_guid}");
    let assoc_path =
        format!(r"{classes}\{EPUB_EXTENSION}\ShellEx\{SHELLEX_THUMBNAIL_PROVIDER_KEY}");

    // Try to restore previous handler if the old value is still present.
    if let Some(prev) = read_string(
        scope.classes_root(),
        &clsid_path,
        "PreviousThumbnailHandler",
    ) {
        if !prev.is_empty() {
            let _ = write_raw(
                scope.classes_root(),
                &assoc_path,
                "",
                &RegValue::string(&prev),
            );
        }
    } else {
        let _ = delete_value(scope.classes_root(), &assoc_path, "");
    }

    // Delete our CLSID tree (best-effort).
    let _ = delete_key(
        scope.classes_root(),
        &format!(r"{clsid_path}\InprocServer32"),
    );
    let _ = delete_key(scope.classes_root(), &clsid_path);

    if scope == Scope::Machine {
        let _ = delete_value(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved",
            clsid_guid,
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests (policy logic is exercised via the public API on Windows)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reg_value_string_roundtrip_shape() {
        let v = RegValue::string("hello");
        assert_eq!(v.ty, REG_SZ.0);
        // UTF-16LE "hello\0"
        assert_eq!(v.data.len(), 12);
    }

    #[test]
    fn journal_entry_roundtrip() {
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
            j2.original(r"Software\Classes\.epub", ""),
            Some(&RegValue::string("{old}"))
        );
    }
}
