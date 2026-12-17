//! Constants shared across the DLL: our CLSID, the EPUB extension, and the
//! well-known Windows GUIDs we register against.

/// String form used by the ownership engine (must match `format!("{{{:?}}}", GUID)`).
pub const CLSID_STR: &str = "{1C4E5C2A-7E51-4F1C-8B6D-AB12CDEF3456}";

pub const FRIENDLY_NAME: &str = "EPUB Thumbnail Provider";
pub const EPUB_EXTENSION: &str = ".epub";
pub const SHELLEX_THUMBNAIL_PROVIDER_KEY: &str = "{e357fccd-a995-4576-b01f-234630154e96}";

#[cfg(windows)]
use windows::core::GUID;

/// The CLSID assigned to *this* thumbnail provider.
#[cfg(windows)]
pub const CLSID_EPUB_THUMBNAIL_PROVIDER: GUID =
    GUID::from_u128(0x1C4E5C2A_7E51_4F1C_8B6D_AB12CDEF3456);
