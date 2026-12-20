// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0599"]
// notes = "busty refuses by name: `join` on a sequence of `u32` (this build joins text: a `&str`, a `String`, or an element whose `Borrow<str>` impl it resolves); rustc answers E0599, whose note is `[u32]: Join<_>`, so the two codes differ and the divergence is recorded here"
//
// `join`'s bound in rustc is `T: Borrow<str>`, and a number does not reach text
// through it: rustc answers `E0599` (`the method `join` exists for struct
// `Vec<u32>`, but its trait bounds were not satisfied … `[u32]: Join<_>``). This
// build refuses it by name and says which set it does join.
//
// The sentence is the one the `Borrow<str>` arm **narrowed**, not a new one: that
// arm took `Id`-shaped elements, so the old text — "this build joins text: a `&str`
// or a `String` element" — would now be wrong about its own build. The positive
// half is `items/join_over_borrow_str_element.rs`, whose `W` element compiles: a
// compiler that went back to the old sentence refuses that case, so the pair pins
// both directions rather than only the refusal. The codes diverging is recorded on
// `rustc_codes` rather than hidden: rustc's `E0599` is a trait-bound answer, this
// build's `BUSTY002` is the surface it names, and retiring the record means
// emitting rustc's code.
// ---
fn main() {
    let v = vec![1u32, 2u32];
    println!("[{}]", v.join(", "));
}
