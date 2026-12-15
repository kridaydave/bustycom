// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// This row was a refusal, and it is kept because the *walk* is the subject: a
// field with no layout inside an **enum variant** — `Buffered { rest:
// vec::IntoIter<&dyn E> }`, which `anyhow` writes (`ChainState::Buffered { rest:
// vec::IntoIter<&dyn StdError> }`, `chain.rs:22`) and which neither variant of this
// program ever builds. The field walk, which names the field, is what lays it out.
// The element row for `&dyn E` exists now, so the variant is laid out and the
// program prints rustc's answer.
//
// The `Option<&u8>` beside it is the other half of the same unit: `next` is a
// reference's option, one word with its `None` in the null data word.
//
// A field with no layout inside an **enum variant**: `Buffered { rest:
// vec::IntoIter<&dyn E> }` is a vector of trait-object references, an element
// shape this build does not carry. `anyhow` writes exactly this
// (`ChainState::Buffered { rest: vec::IntoIter<&dyn StdError> }`, `chain.rs:22`).
//
// The refusal has to be the missing construct, not an internal invariant, and it
// has to name the field: before this row's change the same program read `BUSTY001
// the fields of `Chain` could not be resolved`, at the enum's own line, naming
// neither the field nor the variant. The `code` above is therefore the assertion —
// a build that reported the bare internal code again would fail here even though
// it still refused the program.
//
// The field is written through `alloc::vec::IntoIter`, whose expansion is what makes
// it a `Vec` this build has no element shape for; the refusal for the element itself
// is `vec/vec_of_vec_index_refused.rs`'s neighbour, `vec::<&dyn>` written directly.
// The `stdout` and `exit` lines are what rustc does with this program.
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
