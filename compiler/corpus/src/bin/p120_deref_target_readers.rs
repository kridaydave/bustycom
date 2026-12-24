//! The readers of a `Deref` impl's unsized target stay programs while the value
//! read refuses: `(**self).as_bytes()` inside `impl AsRef<[u8]>`, `(**s).len()`
//! and `(**s).trim()` through `&Text`, `(*s).len()` by value, `(**b).len()` and
//! `(**b).first()` on `Deref<Target = [u8]>`, and the explicit `&(**s)`.
//!
//! The value-position shapes — `fn get(s: &Text) -> &str { (**s) }` and its
//! `impl AsRef<str>` and `[u8]` frames — are refused with rustc's E0308 by
//! `refusals/deref_target_read_in_value_position.rs`,
//! `refusals/deref_target_read_in_as_ref_str.rs` and
//! `refusals/deref_target_slice_read_in_value_position.rs`. A refusal alone
//! cannot catch this build turning a reader back off, so every reader prints a
//! value rustc prints too.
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

fn main() {
    let text = Text(String::from("8 8 4"));
    // The matrix the Captain measured on the same binary.
    println!("as_ref inside the impl {}", text.as_ref().len());
    println!("triple {:?}", triple_through_a_reference(&Text(String::from("  clap  "))));
    let bytes = Bytes(vec![1, 2]);
    println!("slice reads {:?}", slice_reads(&bytes));
    println!("explicit borrow [{}]", explicit_borrow(&text));
}
