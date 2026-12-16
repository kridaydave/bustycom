// kind = "refuse"
// code = "BUSTY002"
// phrase = "`IntoIter<Box<dyn E>>` has no layout in this build"
// stdout = "0\n"
// exit = 0
//
// A parameter whose type is a container of trait objects this build cannot carry
// by value: `&mut vec::IntoIter<Box<dyn E>>` is a vector of owning trait objects,
// and an element that owns its allocation has no element row — giving one up
// releases the block behind it through the vtable, and a container's element walk
// has no release to run — so the declaration's own field has no layout and the
// instantiation at `Box<dyn E>` cannot be formed.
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
// The element was `&dyn E` when `#1047` wrote this row, and `#1046` then made a
// *borrowed* object a two-word element row — so `&dyn E` is carried now and this
// parameter accepts it. The live wall at this position is the owning object, and
// this row is re-spelled to `Box<dyn E>` rather than promoted, because the
// position it exists to test has to keep refusing something.
//
// The body is left as `#1047` wrote it: `vec::Vec::new()` is `Vec` written
// through the module that carries it, which is the shape this build answered
// `E0433 could not find Vec in alloc::vec` for a while — a resolution failure on
// a program rustc compiles. A row that refuses for the type and not for the path
// is the check that the path resolves.
//
// `BUST-571` reduced this from `anyhow`'s `vec::IntoIter<&dyn StdError>` field and
// reported the `BUSTY001`; this is the same reduction one position out. rustc
// 1.100.1 compiles this program and prints `0`.
// ---
extern crate alloc;
use alloc::vec;

pub trait E {}

fn count(r: &mut vec::IntoIter<Box<dyn E>>) -> usize {
    r.len()
}

fn main() {
    let mut it: vec::IntoIter<Box<dyn E>> = vec::Vec::new().into_iter();
    println!("{}", count(&mut it));
}
