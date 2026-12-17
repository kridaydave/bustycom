// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// The receiver-less member of a dependency's trait, reached by the fully-qualified
// path: `<u8 as helper::Joined>::joined(2, 3)`. Nothing in the arguments settles
// `Self` here — the qself does — so the call is the written type's impl, the same
// row the bare `<u8>::joined` spelling would name. This build refused it with
// `E0576` for the reason the two method cases give: the declaration carries the
// name and not the signature.
// ---
fn main() {
    println!("{}", <u8 as helper::Joined>::joined(2, 3));
}
