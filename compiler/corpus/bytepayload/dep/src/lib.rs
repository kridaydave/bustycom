//! A byte walk whose answer is `Option<&[u8]>`: the payload's element crosses the
//! crate boundary in this library's metadata, which is the type a `&str` payload
//! would record wrongly.

pub fn after_prefix<'a>(bytes: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    bytes.strip_prefix(prefix)
}

/// The rest after every leading dash: a loop over the payload, so the caller reads
/// the bytes it walked rather than the tag alone.
pub fn rest_after_dashes(bytes: &[u8]) -> Option<&[u8]> {
    let mut rest = bytes;
    while let Some(tail) = rest.strip_prefix(b"-") {
        rest = tail;
    }
    Some(rest)
}
