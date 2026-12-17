//! Ownership-aware registry lifecycle for the ThumbsUp shell extension.
//!
//! Implements the policy in `ADRs/registry-ownership.md` via a shared engine
//! with pluggable backends (`Win32Backend` in production, in-memory in tests).
//!
//! Production entry points use [`PolicyMode::Compat`] until the follow-up
//! behavior package enables [`PolicyMode::Target`]. See
//! `docs/registry-ownership-harness-PLAN.md` in the APPLY package.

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

/// Register (or repair/update) using the production Win32 backend and
/// [`PolicyMode::Compat`] (behavior-preserving adapters still active).
#[cfg(windows)]
pub fn register(scope: Scope, dll_path: &str) -> std::io::Result<()> {
    let mut backend = win32::Win32Backend;
    engine::register_with(&mut backend, scope, dll_path, PolicyMode::Compat)
        .map_err(RegistryError::into)
}

/// Unregister using the production Win32 backend and [`PolicyMode::Compat`].
#[cfg(windows)]
pub fn unregister(scope: Scope) -> std::io::Result<()> {
    let mut backend = win32::Win32Backend;
    engine::unregister_with(&mut backend, scope, PolicyMode::Compat).map_err(RegistryError::into)
}
