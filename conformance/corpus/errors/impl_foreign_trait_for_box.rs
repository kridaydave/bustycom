// kind = "error"
// code = "E0117"
//
// `Box<u8>` is a shipped type whose pointee is a primitive, so no type the impl
// names is local to the crate either: rustc's E0117, in its "types defined outside
// of the crate" sentence. rustc reports a second error for the destructor (E0184);
// the conformance rig compares the first code, which is the coherence refusal.
// ---
impl Copy for Box<u8> {}

fn main() {
    println!("{}", 1);
}
