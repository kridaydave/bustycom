// kind = "error"
// code = "E0308"
//
// `PartialEq::eq(&1u8, &2i32)` compares two different types, and rustc refuses it:
// `eq` declares `other: &Self`, `Self` is settled by the first argument, and no
// `impl PartialEq<i32> for u8` exists. The qualified path must keep refusing it.
//
// The sentence is the second half of the same wall: before the resolution was fixed
// the refusal named a bound that is satisfied (``u8: PartialEq``), which sent a
// reader to look for an impl that exists. This build names the two types the operator
// refuses; rustc names the two references, because its `eq` takes `&Self`. A fix that
// reached an answer by coercing the operands would print `false` here instead — the
// wrong direction, and the one this row is written to catch.
// ---
fn main() {
    println!("{}", PartialEq::eq(&1u8, &2i32));
}
