// kind = "refuse"
// code = "BUSTY002"
// phrase = "an `into_iter()` by value on a vector that is not a name"
// stdout = "0\n"
// exit = 0
//
// A parameter whose type is a container of trait-object references:
// `&mut vec::IntoIter<&dyn E>`. The *signature* is the subject, and it registers:
// a vector of `&dyn E` is an element of two words, and this unit gave that element
// its row, so a declaration naming one is laid out rather than refused.
//
// What the program still cannot do is *build* the value it passes: `Vec::new()`
// is a temporary, and `into_iter()` by value on one has no binding to empty in
// this build, which is the refusal above. The position this row was written for —
// a parameter, which has no field of the program's to name — used to be answered
// silently: `ty_of` returned `None` with no diagnostic, the function's signature
// was never registered, and the reader got `BUSTY001 `count` has no registered
// signature: registration and lowering disagree`. That internal code on a program
// rustc compiles is what this row exists to keep out, and the row still fails here
// if it comes back.
//
// The positive statement of the same subject — an iterator over `&dyn Trait`
// walked to its end — is `vec/vec_of_dyn_references.rs`.
//
// `BUST-571` reduced this from `anyhow`'s `vec::IntoIter<&dyn StdError>` field and
// reported the `BUSTY001`; this is the same reduction one position out.
// ---
extern crate alloc;

use alloc::vec::{self, Vec};

pub trait E {}

fn count(r: &mut vec::IntoIter<&dyn E>) -> usize {
    r.len()
}

fn main() {
    let mut it: vec::IntoIter<&dyn E> = Vec::new().into_iter();
    println!("{}", count(&mut it));
}
