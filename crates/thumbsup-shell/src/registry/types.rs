//! Shared types for the ownership engine (no Win32 dependency).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Registry hive abstraction (not a live `HKEY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hive {
    Hkcu,
    Hklm,
}

/// Where to write the registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// `HKCU\Software\Classes` — no admin required.
    PerUser,
    /// `HKLM\Software\Classes` — admin required.
    Machine,
}

impl Scope {
    pub fn classes_hive(self) -> Hive {
        match self {
            Scope::PerUser => Hive::Hkcu,
            Scope::Machine => Hive::Hklm,
        }
    }

    pub fn classes_subkey(self) -> &'static str {
        r"Software\Classes"
    }

    pub fn ownership_hive(self) -> Hive {
        match self {
            Scope::PerUser => Hive::Hkcu,
            Scope::Machine => Hive::Hklm,
        }
    }

    pub fn ownership_path(self) -> &'static str {
        match self {
            Scope::PerUser => r"Software\ThumbsUp\Ownership\v1",
            Scope::Machine => r"SOFTWARE\ThumbsUp\Ownership\v1",
        }
    }
}

/// Windows `REG_SZ` type code (stable without linking Win32).
pub const REG_SZ: u32 = 1;

/// Raw registry value: type + bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegValue {
    pub ty: u32,
    /// Raw registry data bytes (may be empty for a present zero-length value).
    pub data: Vec<u8>,
}

impl RegValue {
    pub fn string(s: &str) -> Self {
        let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        let data = unsafe {
            std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            )
            .to_vec()
        };
        Self { ty: REG_SZ, data }
    }

    /// Present empty value (type preserved, zero data bytes).
    pub fn empty(ty: u32) -> Self {
        Self {
            ty,
            data: Vec::new(),
        }
    }

    pub fn as_string(&self) -> Option<String> {
        if self.ty != REG_SZ {
            return None;
        }
        if self.data.is_empty() {
            return Some(String::new());
        }
        let u16s: Vec<u16> = self
            .data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&u16s);
        Some(s.trim_end_matches('\0').to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub full_path: String,
    pub name: String,
    pub original: Option<RegValue>,
    pub installed: Option<RegValue>,
    pub we_created_value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    pub version: u32,
    pub entries: Vec<JournalEntry>,
    pub created_keys: Vec<String>,
}

pub const JOURNAL_VERSION: u32 = 1;

impl Journal {
    pub fn new() -> Self {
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

    /// True if an entry exists for this path/name (original may still be None).
    pub fn has_entry(&self, full_path: &str, name: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.full_path == full_path && e.name == name)
    }

    /// True if an original was already recorded (including explicit None-as-absent
    /// after `set_original(..., None)` once an entry exists with a decision).
    pub fn original_decided(&self, full_path: &str, name: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.full_path == full_path && e.name == name)
    }

    pub fn set_original(&mut self, full_path: &str, name: &str, v: Option<RegValue>) {
        self.entry_mut(full_path, name).original = v;
    }

    /// Set original only when no entry exists yet (preserves migration / provisional).
    pub fn set_original_if_absent(&mut self, full_path: &str, name: &str, v: Option<RegValue>) {
        if !self.has_entry(full_path, name) {
            self.set_original(full_path, name, v);
        }
    }

    pub fn set_installed(&mut self, full_path: &str, name: &str, v: Option<RegValue>) {
        self.entry_mut(full_path, name).installed = v;
    }

    pub fn set_we_created_value(&mut self, full_path: &str, name: &str, created: bool) {
        self.entry_mut(full_path, name).we_created_value = created;
    }

    pub fn original(&self, full_path: &str, name: &str) -> Option<&RegValue> {
        self.entries
            .iter()
            .find(|e| e.full_path == full_path && e.name == name)
            .and_then(|e| e.original.as_ref())
    }

    pub fn installed(&self, full_path: &str, name: &str) -> Option<&RegValue> {
        self.entries
            .iter()
            .find(|e| e.full_path == full_path && e.name == name)
            .and_then(|e| e.installed.as_ref())
    }

    pub fn all_managed_paths(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .map(|e| (e.full_path.clone(), e.name.clone()))
            .collect()
    }
}

impl Default for Journal {
    fn default() -> Self {
        Self::new()
    }
}

/// Engine/backend error. Prefer direct Win32 status codes when available.
#[derive(Debug, Clone)]
pub struct RegistryError {
    pub code: Option<u32>,
    pub message: String,
}

impl RegistryError {
    pub fn message(msg: impl Into<String>) -> Self {
        Self {
            code: None,
            message: msg.into(),
        }
    }

    pub fn from_code(code: u32, message: impl Into<String>) -> Self {
        Self {
            code: Some(code),
            message: message.into(),
        }
    }

    pub fn to_io(&self) -> std::io::Error {
        if let Some(c) = self.code {
            std::io::Error::from_raw_os_error(c as i32)
        } else {
            std::io::Error::other(self.message.clone())
        }
    }
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(c) = self.code {
            write!(f, "{} (code {c})", self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}

impl std::error::Error for RegistryError {}

impl From<RegistryError> for std::io::Error {
    fn from(e: RegistryError) -> Self {
        e.to_io()
    }
}

/// Result of loading the ownership journal (classification).
#[derive(Debug, Clone)]
pub enum JournalLoad {
    Missing,
    Valid(Journal),
    Corrupt,
    UnsupportedVersion { found: u32 },
    Unreadable(RegistryError),
}

impl fmt::Display for JournalLoad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JournalLoad::Missing => write!(f, "missing ownership journal"),
            JournalLoad::Valid(_) => write!(f, "valid ownership journal"),
            JournalLoad::Corrupt => write!(f, "corrupt ownership journal"),
            JournalLoad::UnsupportedVersion { found } => {
                write!(f, "unsupported ownership journal version {found}")
            }
            JournalLoad::Unreadable(e) => write!(f, "unreadable ownership journal: {e}"),
        }
    }
}

/// Policy mode for the shared engine.
///
/// Production entry points use [`PolicyMode::Compat`] until the follow-up
/// behavior package enables Target as the production path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyMode {
    /// Matches pre-extraction production behavior for reads and missing/corrupt journals.
    Compat,
    /// Required safe behavior (typed read errors; non-destructive journal handling).
    /// Available in unit tests only until the production Target flip.
    #[cfg(test)]
    Target,
}
