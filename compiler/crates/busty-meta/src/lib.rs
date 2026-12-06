//! Dependency metadata.
//!
//! Two formats, and they are not the same one. Crates this compiler builds get
//! **this** compiler's `.rmeta`; the sysroot does not, so the reader below has to
//! speak rustc's format, which is unstable and version-locked to the toolchain
//! (`RUSTC_META_VERSION`). That lock is why the reader is its own crate: it is the
//! only place in the tree where a rustc upgrade is a code change.
//!
//! The memory rule is the measured one. A decoded image is **not** a fixed share
//! of its file: `libcore.rmeta` is 63.2 MB and costs +8.5 MB resident when
//! touched, while serde_json's 1.42 MB costs +7.1 MB — 0.13x to 5.0x, so the row
//! is charged per touched image and never as a fraction of the sysroot's 105.8 MB
//! (the Busting Bro drive's `reports/m1-metadata.md`, and `docs/claim-ledger.md`). What a per-item pipeline
//! keeps is the index of the images it has touched, lazily decoded.

use busty_span::Footprint;

/// The toolchain whose `.rmeta` layout the reader below is written against.
pub const RUSTC_META_VERSION: &str = "1.99.0";

#[derive(Debug, PartialEq, Eq)]
pub enum MetaError {
    /// The reader is not written yet: the file was found and refused, not ignored.
    NotBuilt,
    /// The image was produced by a different toolchain version.
    Version { found: String },
    /// The bytes are not the format this reader knows.
    Corrupt,
}

/// One dependency's decoded index: the items, types and impls a crate may refer
/// to, resolved lazily by name path.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct MetaIndex {
    pub name: String,
    /// The crate's own rows are decoded on demand; nothing else is retained.
    pub touched_items: usize,
}

impl Footprint for MetaIndex {
    fn resident_bytes(&self) -> u64 {
        (self.name.len() + 64 + self.touched_items * 48) as u64
    }
}

/// Read a rustc-format image. The version check comes first and fails by name:
/// a wrong-toolchain image is a diagnostic, never a best-effort decode.
pub fn read_rustc_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    if bytes.is_empty() {
        return Err(MetaError::Corrupt);
    }
    Err(MetaError::NotBuilt)
}

/// The format this compiler writes for crates it compiled itself.
pub fn write_meta(index: &MetaIndex) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"BUSTYMETA\0");
    out.extend_from_slice(index.name.as_bytes());
    out
}

pub fn read_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    let rest = bytes.strip_prefix(b"BUSTYMETA\0").ok_or(MetaError::Corrupt)?;
    Ok(MetaIndex { name: String::from_utf8_lossy(rest).into_owned(), touched_items: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_format_round_trips() {
        let index = MetaIndex { name: "dep".to_owned(), touched_items: 0 };
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap().name, "dep");
    }

    #[test]
    fn an_unknown_image_is_refused_not_ignored() {
        assert_eq!(read_rustc_meta(b"junk").err(), Some(MetaError::NotBuilt));
        assert_eq!(read_rustc_meta(b"").err(), Some(MetaError::Corrupt));
    }
}
