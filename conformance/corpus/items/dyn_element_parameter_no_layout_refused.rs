// kind = "refuse"
// code = "BUSTY002"
// phrase = "`IntoIter<&dyn E>` has no layout in this build"
// stdout = "0\n"
// exit = 0
//
// A parameter whose type is a container of trait-object references:
// `&mut vec::IntoIter<&dyn E>` is a vector of `&dyn E`, an element shape this
// build does not carry, so the declaration's own field has no layout and the
// instantiation at `&dyn E` cannot be formed.
//
// This row is a parameter on purpose. The field position is
// `enum_field_no_layout_refused.rs`'s, and it names the field the program wrote.
// A parameter has no field of the program's to name, and that position used to be
// answered *silently*: `ty_of` returned `None` with no diagnostic, the function's
// signature was never registered, and the reader got `BUSTY001 `count` has no
// registered signature: registration and lowering disagree` — the internal code,
// on a program rustc compiles and runs. The refusal here belongs to the phase that
// reads the written type, and it names that type.
//
// `BUST-571` reduced this from `anyhow`'s `vec::IntoIter<&dyn StdError>` field and
// reported the `BUSTY001`; this is the same reduction one position out.
// ---
extern crate alloc;
use alloc::vec;

pub trait E {}

fn count(r: &mut vec::IntoIter<&dyn E>) -> usize {
    r.len()
}

fn main() {
    let mut it: vec::IntoIter<&dyn E> = vec::Vec::new().into_iter();
    println!("{}", count(&mut it));
}
