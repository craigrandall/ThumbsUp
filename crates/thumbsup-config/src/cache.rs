//! Clear the Windows thumbnail cache so freshly-changed thumbnails appear
//! immediately in Explorer. The cleanest, most portable way to do this is
//! to shell out to the built-in `cleanmgr.exe` or to delete the cache
//! files directly. We use the direct-delete approach so the user sees an
//! immediate result.

#![cfg(windows)]

use std::path::PathBuf;

/// Outcome of a cache-clear attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearCacheReport {
    /// Files successfully deleted.
    pub deleted: usize,
    /// Matching files that could not be deleted (typically locked by Explorer).
    pub skipped: usize,
}

/// Returns the per-user thumbnail-cache directory.
fn cache_dir() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    Some(PathBuf::from(local).join(r"Microsoft\Windows\Explorer"))
}

fn is_cache_db(name: &str) -> bool {
    (name.starts_with("thumbcache_") || name.starts_with("iconcache_")) && name.ends_with(".db")
}

/// Delete `thumbcache_*.db` and `iconcache_*.db` in the per-user Explorer
/// cache directory.
///
/// * Returns [`Err`] if `LOCALAPPDATA` is unset or the cache directory cannot
///   be read — the caller must not report success in those cases.
/// * Per-file delete failures (files in use) increment `skipped` and do not
///   fail the overall operation.
pub fn clear_thumbnail_cache() -> std::io::Result<ClearCacheReport> {
    let dir = cache_dir()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "LOCALAPPDATA not set"))?;

    let entries = std::fs::read_dir(&dir)?;

    let mut deleted = 0;
    let mut skipped = 0;

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !is_cache_db(&name) {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => deleted += 1,
            Err(_) => skipped += 1,
        }
    }

    Ok(ClearCacheReport { deleted, skipped })
}
