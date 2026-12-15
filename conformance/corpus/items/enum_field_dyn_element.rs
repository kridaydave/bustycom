// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A field whose type is a container of trait-object references inside an **enum
// variant**: `Buffered { rest: vec::IntoIter<&dyn E> }`, which `anyhow` writes
// (`ChainState::Buffered { rest: vec::IntoIter<&dyn StdError> }`, `chain.rs:22`)
// and which neither variant of this program ever builds.
//
// This row was a refusal until the element row for `&dyn E` existed, and it is
// kept because the *walk* is the subject: a variant's field is laid out by the
// field walk, which names the field, and the variant that is never built still has
// to be laid out. The `Option<&u8>` beside it is the other half: `next` is a
// reference's option, one word with its `None` in the null data word.
// ---
extern crate alloc;

use alloc::vec;

pub trait E {}

enum Chain<'a> {
    Linked { next: Option<&'a u8> },
    Buffered { rest: vec::IntoIter<&'a (dyn E + 'static)> },
}

fn main() {
    let x: u8 = 5;
    let c: Chain = Chain::Linked { next: Some(&x) };
    match c {
        Chain::Linked { next } => println!("{}", *next.unwrap()),
        Chain::Buffered { rest } => println!("{}", rest.len()),
    }
}
