// kind = "error"
// code = "E0515"
//
// A reference to a binding leaves through the **field of a struct literal**. The
// literal `F { r: &y }` is a value this frame built and `y` is a binding it owns, so
// `F { r: &y }.r` hands the caller a reference into storage that goes with the call —
// rustc's `E0515`, "cannot return value referencing local variable `y`".
//
// The place walk did not model the field projection of a literal and answered "this
// divide is fine" for a shape it had never classified, which is the one answer a
// classifier may not give: the program compiled and printed `5`. The neighbour that
// must keep compiling is the same projection of the same literal over a `&`
// parameter — `returned_field_of_a_parameter.rs` — where the reference the field
// holds is the caller's.
// ---
struct F<'a> {
    r: &'a u32,
}

fn take(x: &u32) -> &u32 {
    let y = 5;
    F { r: &y }.r
}

fn main() {
    let n = 7u32;
    println!("{}", take(&n));
}
