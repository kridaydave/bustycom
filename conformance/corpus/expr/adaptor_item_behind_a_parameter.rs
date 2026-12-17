// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A struct field whose type is a nested iterator adaptor whose item is a
// *reference to the struct's own type parameter*:
//
//     Map<Flatten<Iter<'a, Vec<AnyValue>>>, fn(&AnyValue) -> &'a T>
//
// This is `ValuesRef` in `clap_builder`'s `parser/matches/arg_matches.rs:1497`
// verbatim, and it was that crate's first wall — 130 errors behind one refusal,
// `an iterator adaptor type whose item this build cannot name from its arguments`.
//
// The adaptor's item has to be named from the declaration, before any
// instantiation supplies `T`, and `ElemTy::of` had no row for a reference whose
// pointee is a parameter: `is_reference()`'s four shapes are the ones
// `reference_layers` walks, and a `ParamRef` is not among them because nothing
// dereferences it before substitution. It is one word — the same word every
// reference is — so it is an `ElemTy::RefTo` row naming the reference itself, and
// substitution replaces it exactly as it replaces the field's own type.
//
// `fn(&u8) -> T`, the parameter by value, already worked; that is what makes this
// shape the discriminator rather than a guess.
//
// The program names the type and takes the function it belongs to, but does not
// *instantiate* the chain: a body that does still reaches codegen with the open
// type `&{type parameter}` (`BUSTY001`), which is a monomorphisation unit of its
// own and not this row.
// ---
use std::iter::{Flatten, Map};
use std::slice::Iter;

struct AnyValue(u8);

struct ValuesRef<'a, T> {
    iter: Map<Flatten<Iter<'a, Vec<AnyValue>>>, fn(&AnyValue) -> &'a T>,
    len: usize,
}

fn len_of<'a, T>(v: &ValuesRef<'a, T>) -> usize {
    v.len
}

fn main() {
    let present = len_of::<u8> as usize > 0;
    println!("{}", present);
}
