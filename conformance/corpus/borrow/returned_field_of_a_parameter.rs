// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The neighbour of `returned_field_of_a_struct_literal.rs` that must keep compiling:
// the same literal and the same field projection, over a `&` parameter instead of a
// binding the frame owns. The reference the field holds is the caller's, so the
// returned borrow's source is the argument and rustc builds it.
//
// A classifier that answers "the place is fine" for a projection it does not model
// cannot be fixed by refusing the projection outright — that would take this program
// with it — so the projection is walked to the value its field holds and this row is
// what holds it to that.
// ---
struct F<'a> {
    r: &'a u32,
}

fn take(x: &u32) -> &u32 {
    F { r: x }.r
}

fn main() {
    let n = 7u32;
    println!("{}", take(&n));
}
