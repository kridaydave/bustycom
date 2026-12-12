// kind = "error"
// code = "E0277"
//
// The alias is the third route to the same def, and `align_of` meets the same
// refusal through it. The route matters because an alias of `CStr` used to be an
// ordinary zero-layout ADT to this build, which is how a size query over it
// answered 0 rather than refusing (`errors/cstr_size_through_a_type_alias`); the
// alignment query was the spelling nothing pinned, and a sized stand-in answers 1
// for it where rustc refuses the question.
//
// Measured on `a44e0a89d`: the alias itself had no implementation yet, so the
// route could not exist to be wrong. #289 made aliases real and keyed the
// refusal on the def, which is what this row holds — the third spelling of one
// def, asked for its alignment rather than its size.
// ---
type C = core::ffi::CStr;

fn main() {
    println!("{}", core::mem::align_of::<C>());
}
