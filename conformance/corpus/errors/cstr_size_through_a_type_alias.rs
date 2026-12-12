// kind = "error"
// code = "E0277"
//
// The alias is a second route to the same def, and it must meet the same refusal: an
// alias of `core::ffi::CStr` that reached `size_of` as an ordinary sized ADT would
// answer a number for a type with no size. Aliases exist in this build now (#289),
// which is what makes the row checkable rather than an unimplemented feature's edge.
// ---
type C = core::ffi::CStr;

fn main() {
    println!("{}", core::mem::size_of::<C>());
}
