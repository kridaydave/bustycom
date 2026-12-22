//! A `Deref` impl's target read in **place position**: `(**self).as_ref()`, the
//! body of clap_builder's `impl AsRef<OsStr> for Str` (`builder/str.rs:154`).
//!
//! The place itself is one this build cannot name — the impl's `deref` hands back
//! a reference and a projection chain starts at a local — but every *reader* of
//! that place reads the reference the call returns, so a reader takes the value
//! and a writer keeps the refusal. The two-level chain (`(**o)` walking two
//! `Deref` impls) is still refused by name: one level is lowered, two are not.
//!
//! Every line prints, and the guards are the last three: a `len` read with no
//! star, the wrapper's own method, and the field of a sized target, all of which
//! answered before this and must answer the same. A *method* on a sized target in
//! place position is still refused — the reference the call returns owns nothing
//! this build may read a copy of — so it is not in this program.

use std::ops::Deref;

struct Text(String);

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl Text {
    fn own_len(&self) -> usize {
        self.0.len()
    }
    fn as_bytes(&self) -> usize {
        999
    }
}

// The wall: the target read in place position, inside a trait impl.
impl AsRef<[u8]> for Text {
    fn as_ref(&self) -> &[u8] {
        (**self).as_bytes()
    }
}

fn bytes_through_a_user_deref(text: &Text) -> &[u8] {
    (**text).as_bytes()
}

fn trim_through_a_user_deref(text: &Text) -> &str {
    (**text).trim()
}

fn len_through_a_user_deref(text: &Text) -> usize {
    (**text).len()
}

fn len_by_value(text: Text) -> usize {
    (*text).len()
}

struct Bytes(Vec<u8>);

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

fn bytes_len(bytes: &Bytes) -> usize {
    (**bytes).len()
}

fn bytes_first(bytes: &Bytes) -> Option<u8> {
    (**bytes).first().copied()
}

struct Inner {
    n: usize,
}

struct Outer(Inner);

impl Deref for Outer {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

fn inner_field(outer: &Outer) -> usize {
    (**outer).n
}

fn main() {
    let text = Text(String::from("  clap_builder  "));
    // The wall, through the impl and through a plain fn.
    println!("as_ref inside the impl {}", text.as_ref().len());
    println!("as_bytes in place {}", bytes_through_a_user_deref(&text).len());
    println!("trim in place [{}]", trim_through_a_user_deref(&text));
    println!("len in place {}", len_through_a_user_deref(&text));
    println!("len by value {}", len_by_value(Text(String::from("four"))));
    // A slice target, read for its length, its first element and its text.
    let bytes = Bytes(vec![1, 2, 3, 4]);
    println!("slice len in place {}", bytes_len(&bytes));
    println!("slice first in place {:?}", bytes_first(&bytes));
    // A sized user target: the field and the method, in place position.
    let outer = Outer(Inner { n: 21 });
    println!("field in place {}", inner_field(&outer));
    // The guards.
    println!("no star {}", text.len());
    println!("own method {}", text.own_len());
    println!("own as_bytes {}", text.as_bytes());
}
