//! The readers of a `Deref` impl's unsized target stay programs while the value
//! read refuses: `(**self).as_bytes()` inside `impl AsRef<[u8]>`,
//! `(**self).as_ref()` inside `impl AsRef<OsStr>` (clap_builder's
//! `builder/str.rs:154`), `(**s).len()`, `(**s).trim()`, `(**s).to_string()`,
//! `(**s).chars()` and `(**s).is_char_boundary(..)` through `&Text`, `(*s).len()`
//! by value, `(**b).len()` and `(**b).first()` on `Deref<Target = [u8]>`, and the
//! explicit `&(**s)`.
//!
//! The value-position shapes — `fn get(s: &Text) -> &str { (**s) }` and its
//! `impl AsRef<str>` and `[u8]` frames — are refused with rustc's E0308 by
//! `refusals/deref_target_read_in_value_position.rs`,
//! `refusals/deref_target_read_in_as_ref_str.rs` and
//! `refusals/deref_target_slice_read_in_value_position.rs`. A refusal alone
//! cannot catch this build turning a reader back off, so every reader prints a
//! value rustc prints too.
use std::ffi::OsStr;
use std::ops::Deref;

struct Text(String);

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<[u8]> for Text {
    fn as_ref(&self) -> &[u8] {
        (**self).as_bytes()
    }
}

fn triple_through_a_reference(s: &Text) -> (usize, usize, usize) {
    ((**s).len(), (*s).len(), (**s).trim().len())
}

struct Bytes(Vec<u8>);

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

fn slice_reads(s: &Bytes) -> (usize, bool) {
    ((**s).len(), (**s).first().is_some())
}

fn explicit_borrow(s: &Text) -> &str {
    &(**s)
}

fn pool_reads(s: &Text) -> (String, usize, bool) {
    ((**s).to_string(), (**s).chars().count(), (**s).is_char_boundary(2))
}

struct Word(String);

impl Deref for Word {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<OsStr> for Word {
    fn as_ref(&self) -> &OsStr {
        (**self).as_ref()
    }
}

fn main() {
    let text = Text(String::from("8 8 4"));
    // The matrix the Captain measured on the same binary.
    println!("as_ref inside the impl {}", text.as_ref().len());
    println!("triple {:?}", triple_through_a_reference(&Text(String::from("  clap  "))));
    let bytes = Bytes(vec![1, 2]);
    println!("slice reads {:?}", slice_reads(&bytes));
    println!("explicit borrow [{}]", explicit_borrow(&text));
    let word = Word(String::from("clap"));
    let as_os: &OsStr = word.as_ref();
    println!("os_str [{}]", as_os.to_str().unwrap());
    println!("pool reads {:?}", pool_reads(&Text(String::from("clap"))));
}
