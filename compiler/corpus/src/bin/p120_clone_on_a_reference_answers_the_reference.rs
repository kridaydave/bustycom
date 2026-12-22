//! `clone` on a *shared reference* answers the reference, not whatever the
//! pointee's `Deref` target would clone. rustc's probe asks three candidates in
//! order: the pointee's own `Clone` (its `self` type *is* the reference as
//! written, so it is the first by-value pick), then the blanket
//! `impl<T: ?Sized> Clone for &T`, and only then a `Deref` step.
//!
//! This build took the `Deref` step, so `&S` where `S: Deref<Target = str>`
//! answered `&str` and an `Outer: Deref<Target = Inner>` chain answered `Inner`.
//! Both print the same `len()` as the right answer in most programs, which is
//! why nothing saw it: every line below therefore prints a *size*, so the two
//! answers cannot print the same bytes. `&S` is 8 bytes and `S` is 24, `&str` is
//! 16, `Inner` is 24.
//!
//! The first and fourth lines are the guard the other way round: a pointee with
//! its own `Clone` still answers with the pointee (`&Own` is `Own`, `&Bytes` is
//! `Bytes`), because that impl is rustc's first candidate and the reference's
//! blanket row is the second.

use std::mem::size_of_val;
use std::ops::{Deref, DerefMut};

struct Own(String);

impl Deref for Own {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl Clone for Own {
    fn clone(&self) -> Own {
        Own(self.0.clone())
    }
}

struct Plain(String);

impl Deref for Plain {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

struct Bytes(Vec<u8>);

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl DerefMut for Bytes {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

impl Clone for Bytes {
    fn clone(&self) -> Bytes {
        Bytes(self.0.clone())
    }
}

struct Inner(String);

impl Deref for Inner {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl Clone for Inner {
    fn clone(&self) -> Inner {
        Inner(self.0.clone())
    }
}

struct Outer(Inner);

impl Deref for Outer {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

fn main() {
    // The pointee's own `Clone` first: `&Own` clones to `Own`.
    let own = Own(String::from("abcd"));
    let borrow: &Own = &own;
    let cloned: Own = borrow.clone();
    println!("own {} {}", size_of_val(&cloned), cloned.len());

    // The reference's own row second: `Plain` is not `Clone`, so the answer is
    // `&Plain` — a word — and never the `&str` its deref target would clone.
    let plain = Plain(String::from("abcd"));
    let borrow: &Plain = &plain;
    let cloned: &Plain = borrow.clone();
    println!("plain {} {}", size_of_val(&cloned), cloned.len());

    // `&String`: the pointee's own `Clone`, unchanged by any of this.
    let text = String::from("abcd");
    let borrow: &String = &text;
    let cloned: String = borrow.clone();
    println!("string {} {}", size_of_val(&cloned), cloned.len());

    // A `Deref<Target = [u8]>` with a `DerefMut` beside it: the pointee's own
    // `Clone` again, through a shared receiver.
    let bytes = Bytes(vec![1u8, 2, 3]);
    let borrow: &Bytes = &bytes;
    let cloned: Bytes = borrow.clone();
    println!("bytes {} {}", size_of_val(&cloned), cloned.len());

    // A `Deref` chain two deep: `Outer` is not `Clone`, so the reference wins
    // over the chain's first target, which is.
    let outer = Outer(Inner(String::from("abcd")));
    let borrow: &Outer = &outer;
    let cloned: &Outer = borrow.clone();
    println!("chain {}", size_of_val(&cloned));

    // And a `&mut` receiver is rustc's reborrow into the pointee's own `Clone`:
    // `&mut T` is not `Clone`, so the answer is `T`.
    let mut mutable = Bytes(vec![3u8]);
    let borrow: &mut Bytes = &mut mutable;
    let cloned = borrow.clone();
    println!("mut {}", size_of_val(&cloned));
}
