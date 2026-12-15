// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A field inside an **enum variant**: `Buffered { rest: vec::IntoIter<&dyn E> }`
// is a vector of trait-object references. `anyhow` writes exactly this
// (`ChainState::Buffered { rest: vec::IntoIter<&dyn StdError> }`, `chain.rs:22`),
// and `#1046` made a borrowed object a two-word element row, so the variant is
// laid out and the program runs.
//
// Before that the refusal was an internal invariant, not the missing construct:
// the same program read `BUSTY001 the fields of `Chain` could not be resolved`,
// at the enum's own line, naming neither the field nor the variant — and `#987`
// made it `BUSTY002` naming the field. The surface is implemented now, so the row
// is a `pass` row and compares rustc 1.100.1's bytes.
//
// The field is written through `alloc::vec::IntoIter`, whose expansion is what
// makes it a `Vec`; the element itself is `vec_of_vec_index_refused.rs`'s
// neighbour, `vec::<&dyn>` written directly.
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
