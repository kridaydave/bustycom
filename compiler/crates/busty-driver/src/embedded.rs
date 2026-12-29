//! The embedded Rust source this compiler splices into a crate.
//!
//! Each literal lives in `src/embedded/<NAME>.rs.txt` as the Rust text a
//! maintainer reads, comments and all. `build.rs` drops the comment lines — the
//! copy a compile splices leaves them behind anyway — packs the stripped text,
//! and emits a `LazyText` accessor per file, so the compiler's own image holds
//! neither prose no compile parses nor uncompressed copies.

use std::sync::OnceLock;

/// Packed embedded text, unpacked on first use.
pub struct LazyText {
    packed: &'static [u8],
    text: OnceLock<&'static str>,
}

impl LazyText {
    pub const fn new(packed: &'static [u8]) -> Self {
        Self { packed, text: OnceLock::new() }
    }

    pub fn get(&self) -> &'static str {
        *self.text.get_or_init(|| {
            Box::leak(
                String::from_utf8(unpack_bytes(self.packed))
                    .expect("embedded fragment is UTF-8")
                    .into_boxed_str(),
            )
        })
    }

    /// Read the text without keeping the unpacked copy: a scan that only asks a
    /// question about a fragment (does it declare this name, does it name that
    /// module) must not leave 100 kB of unpacked prose resident for every
    /// fragment a crate never splices.
    pub fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        if let Some(text) = self.text.get() {
            return f(text);
        }
        let text = unpack_bytes(self.packed);
        f(std::str::from_utf8(&text).expect("embedded fragment is UTF-8"))
    }
}

include!(concat!(env!("OUT_DIR"), "/embedded_text.rs"));

/// Unpack one LZSS payload produced by `build.rs` (`pack_bytes`), whose first
/// four bytes are the original length.
pub(crate) fn unpack_bytes(packed: &[u8]) -> Vec<u8> {
    let len = u32::from_le_bytes([packed[0], packed[1], packed[2], packed[3]]) as usize;
    let bits = &packed[4..];
    let mut out = Vec::with_capacity(len);
    let mut bit = 0usize;
    let mut read = |width: u32| -> u32 {
        let mut value = 0u32;
        for k in 0..width {
            let b = (bits[bit / 8] >> (bit % 8)) & 1;
            value |= (b as u32) << k;
            bit += 1;
        }
        value
    };
    while out.len() < len {
        if read(1) == 0 {
            out.push(read(8) as u8);
        } else {
            let offset = read(12) as usize;
            let count = read(4) as usize + 3;
            let start = out.len() - offset;
            for k in 0..count {
                let byte = out[start + k];
                out.push(byte);
            }
        }
    }
    out
}
