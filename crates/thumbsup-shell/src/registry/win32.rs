//! Win32 registry backend. Maps `Reg*` return codes directly (no `GetLastError`).

#![cfg(windows)]

use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

use super::backend::RegistryBackend;
use super::types::{Hive, RegValue, RegistryError};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn hive_to_hkey(hive: Hive) -> HKEY {
    match hive {
        Hive::Hkcu => HKEY_CURRENT_USER,
        Hive::Hklm => HKEY_LOCAL_MACHINE,
    }
}

/// ERROR_FILE_NOT_FOUND / ERROR_PATH_NOT_FOUND.
fn is_not_found(code: u32) -> bool {
    code == 2 || code == 3
}

pub struct Win32Backend;

impl RegistryBackend for Win32Backend {
    fn read_value(
        &self,
        root: Hive,
        path: &str,
        name: &str,
    ) -> Result<Option<RegValue>, RegistryError> {
        let hroot = hive_to_hkey(root);
        let sub_w = wide(path);
        let mut hkey = HKEY::default();
        let r = unsafe { RegOpenKeyExW(hroot, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) };
        if r != ERROR_SUCCESS {
            if is_not_found(r.0) {
                return Ok(None);
            }
            return Err(RegistryError::from_code(r.0, "RegOpenKeyExW"));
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
        if r != ERROR_SUCCESS {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if is_not_found(r.0) {
                return Ok(None);
            }
            return Err(RegistryError::from_code(r.0, "RegQueryValueExW size"));
        }
        // Present zero-length: keep type + empty data (not absence).
        if size == 0 {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return Ok(Some(RegValue {
                ty: ty.0,
                data: Vec::new(),
            }));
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
            if is_not_found(r.0) {
                return Ok(None);
            }
            return Err(RegistryError::from_code(r.0, "RegQueryValueExW data"));
        }
        buf.truncate(size_inout as usize);
        Ok(Some(RegValue {
            ty: ty.0,
            data: buf,
        }))
    }

    fn write_value(
        &mut self,
        root: Hive,
        path: &str,
        name: &str,
        value: &RegValue,
    ) -> Result<(), RegistryError> {
        let hroot = hive_to_hkey(root);
        let sub_w = wide(path);
        let mut hkey = HKEY::default();
        let mut disp = REG_CREATE_KEY_DISPOSITION::default();
        let r = unsafe {
            RegCreateKeyExW(
                hroot,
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
            return Err(RegistryError::from_code(r.0, "RegCreateKeyExW"));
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
            return Err(RegistryError::from_code(r.0, "RegSetValueExW"));
        }
        Ok(())
    }

    fn ensure_key(&mut self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        let hroot = hive_to_hkey(root);
        let sub_w = wide(path);
        let mut hkey = HKEY::default();
        let mut disp = REG_CREATE_KEY_DISPOSITION::default();
        let r = unsafe {
            RegCreateKeyExW(
                hroot,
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
            return Err(RegistryError::from_code(r.0, "RegCreateKeyExW ensure"));
        }
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        Ok(disp.0 == 1) // REG_CREATED_NEW_KEY
    }

    fn delete_value(&mut self, root: Hive, path: &str, name: &str) -> Result<(), RegistryError> {
        let hroot = hive_to_hkey(root);
        let sub_w = wide(path);
        let mut hkey = HKEY::default();
        let r =
            unsafe { RegOpenKeyExW(hroot, PCWSTR(sub_w.as_ptr()), 0, KEY_SET_VALUE, &mut hkey) };
        if r != ERROR_SUCCESS {
            if is_not_found(r.0) {
                return Ok(());
            }
            return Err(RegistryError::from_code(r.0, "RegOpenKeyExW delete_value"));
        }
        let name_w = wide(name);
        let r = unsafe { RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr())) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if r != ERROR_SUCCESS && !is_not_found(r.0) {
            return Err(RegistryError::from_code(r.0, "RegDeleteValueW"));
        }
        Ok(())
    }

    fn delete_key(&mut self, root: Hive, path: &str) -> Result<(), RegistryError> {
        let hroot = hive_to_hkey(root);
        let w = wide(path);
        let r = unsafe { RegDeleteKeyW(hroot, PCWSTR(w.as_ptr())) };
        if r != ERROR_SUCCESS && !is_not_found(r.0) {
            return Err(RegistryError::from_code(r.0, "RegDeleteKeyW"));
        }
        Ok(())
    }

    fn key_is_empty(&self, root: Hive, path: &str) -> Result<bool, RegistryError> {
        use windows::core::PWSTR;
        let hroot = hive_to_hkey(root);
        let sub_w = wide(path);
        let mut hkey = HKEY::default();
        let r = unsafe { RegOpenKeyExW(hroot, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) };
        if r != ERROR_SUCCESS {
            if is_not_found(r.0) {
                return Ok(true);
            }
            return Err(RegistryError::from_code(r.0, "RegOpenKeyExW key_is_empty"));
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
            return Err(RegistryError::from_code(r.0, "RegQueryInfoKeyW"));
        }
        Ok(value_count == 0 && subkey_count == 0)
    }
}

#[cfg(test)]
mod win32_tests {
    use super::*;
    use crate::registry::backend::RegistryBackend;
    use crate::registry::types::{Hive, REG_SZ};

    /// Zero-length present value must round-trip as Some(empty data), not None.
    #[test]
    fn win32_zero_length_value_roundtrip() {
        let mut backend = Win32Backend;
        let path = format!(
            r"Software\ThumbsUp\Test\ZeroLen\{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let name = "EmptyPresent";

        struct Cleanup<'a> {
            backend: &'a mut Win32Backend,
            path: String,
            name: &'static str,
        }
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = self.backend.delete_value(Hive::Hkcu, &self.path, self.name);
                let _ = self.backend.delete_key(Hive::Hkcu, &self.path);
            }
        }
        let guard = Cleanup {
            backend: &mut backend,
            path: path.clone(),
            name,
        };

        let _ = guard.backend.delete_value(Hive::Hkcu, &path, name);
        let _ = guard.backend.delete_key(Hive::Hkcu, &path);

        guard
            .backend
            .write_value(
                Hive::Hkcu,
                &path,
                name,
                &RegValue {
                    ty: REG_SZ,
                    data: Vec::new(),
                },
            )
            .expect("write zero-length REG_SZ");

        let got = guard
            .backend
            .read_value(Hive::Hkcu, &path, name)
            .expect("read")
            .expect("zero-length present value must not be None");
        assert_eq!(got.ty, REG_SZ);
        assert!(
            got.data.is_empty(),
            "data must be empty, got {} bytes",
            got.data.len()
        );
    }
}
