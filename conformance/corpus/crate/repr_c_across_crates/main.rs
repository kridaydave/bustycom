// kind = "pass"
// stdout = "6 2\n"
// exit = 0
//
// A `#[repr(C)]` type's layout is the declaring crate's, and a dependent places it
// as that crate did. The image carried no `repr` field, so the reader built every
// imported type with `c_order: false` and reordered the fields by alignment:
// `Odd` is 6 bytes in declaration order and 4 reordered, which is a size a
// dependent computed and printed as a number rather than refused.
// ---
fn main() {
    println!(
        "{} {}",
        core::mem::size_of::<helper::Odd>(),
        core::mem::align_of::<helper::Odd>()
    );
}
