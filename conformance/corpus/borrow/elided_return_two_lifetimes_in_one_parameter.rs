// kind = "error"
// code = "E0106"
//
// One parameter, **two distinct** lifetimes, an elided return: `fn f<'a, 'b>(x: &'a
// &'b u32) -> &u32` is rustc's `E0106`, because a count of distinct lifetimes per
// parameter sums to two here and the return does not say which one it means.
//
// This is the neighbour that keeps `elided_return_nested_lifetimes_one_position.rs`
// from being satisfied by counting nothing: the same shape with both positions named
// `'a` is a program, and with `'a` and `'b` it is not.
// ---
fn deref_twice<'a, 'b>(x: &'a &'b u32) -> &u32 {
    x
}

fn main() {
    let n = 5u32;
    let r = &n;
    println!("{}", deref_twice(&r));
}
