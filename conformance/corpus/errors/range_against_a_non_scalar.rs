// kind = "error"
// code = "E0308"
//
// ---
// A range's ends are scalars, so a range pattern against a type with no scalar to
// compare is rustc's `E0308`: "expected `Option<u8>`, found integer". This build
// refused it as an unimplemented surface (`BUSTY002`) while a range against a
// reference the default binding mode reads through was refused the same way — and
// a code is what a build system classifies on, so the two are one refusal only if
// they are one code.
//
// The scrutinee is named as rustc names it: `Option<u8>` here, and `String` for
// `match &s { 0..=9 }`, where the message prints the type behind the borrow
// because the pattern is matched against what the borrow names.
fn main() {
    let o: Option<u8> = Some(3);
    match o {
        0..=9 => println!("inside"),
        _ => println!("outside"),
    }
}
