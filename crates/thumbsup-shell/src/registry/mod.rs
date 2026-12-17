//! Ownership-aware registry lifecycle for the ThumbsUp shell extension.
//!
//! Production entry points use [`PolicyMode::Compat`] until the Target flip.

pub mod backend;
pub mod engine;
pub mod types;

#[cfg(test)]
pub mod memory;

#[cfg(windows)]
pub mod win32;

#[cfg(test)]
mod tests;

pub use types::{PolicyMode, Scope};

use types::RegistryError;

#[cfg(windows)]
pub fn register(scope: Scope, dll_path: &str) -> std::io::Result<()> {
    let mut backend = win32::Win32Backend;
    engine::register_with(&mut backend, scope, dll_path, PolicyMode::Compat)
        .map_err(RegistryError::into)
}

#[cfg(windows)]
pub fn unregister(scope: Scope) -> std::io::Result<()> {
    let mut backend = win32::Win32Backend;
    engine::unregister_with(&mut backend, scope, PolicyMode::Compat).map_err(RegistryError::into)
}
