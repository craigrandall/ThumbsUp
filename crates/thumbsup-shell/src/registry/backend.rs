//! Registry backend trait.

use super::types::{Hive, RegValue, RegistryError};

/// Low-level registry operations used by the ownership engine.
///
/// `read_value` must distinguish:
/// - `Ok(Some(v))` — present (including zero-length data; preserve `ty` + empty `data`)
/// - `Ok(None)` — key or value absent
/// - `Err(_)` — open/query failed for a non-absence reason
///
/// Absent **key** and absent **value** are both `Ok(None)` (intentional).
/// A present value with zero data bytes must **not** be reported as `Ok(None)`.
pub trait RegistryBackend {
    fn read_value(
        &self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<Option<RegValue>, RegistryError>;

    fn write_value(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
        value: &RegValue,
    ) -> Result<(), RegistryError>;

    /// Ensure `path` exists. Returns `true` if **this call** created the leaf key.
    /// Prefer [`ensure_key_path`] in the engine for intermediate tracking.
    fn ensure_key(&mut self, root: Hive, path: &str) -> Result<bool, RegistryError>;

    fn delete_value(&mut self, root: Hive, path: &str, name: &str) -> Result<(), RegistryError>;

    fn delete_key(&mut self, root: Hive, path: &str) -> Result<(), RegistryError>;

    fn key_is_empty(&self, root: Hive, path: &str) -> Result<bool, RegistryError>;
}

/// Create each path prefix; return every prefix this call newly created.
pub fn ensure_key_path<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    root: Hive,
    full_path: &str,
) -> Result<Vec<String>, RegistryError> {
    let mut created = Vec::new();
    let mut acc = String::new();
    for seg in full_path.split('\\').filter(|s| !s.is_empty()) {
        if !acc.is_empty() {
            acc.push('\\');
        }
        acc.push_str(seg);
        if backend.ensure_key(root, &acc)? {
            created.push(acc.clone());
        }
    }
    Ok(created)
}
