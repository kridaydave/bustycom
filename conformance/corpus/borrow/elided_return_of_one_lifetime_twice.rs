// kind = "error"
// code = "E0106"
//
// The same rule read the way it is easy to get wrong: both parameters write the
// **same** lifetime `'a`, and the return still elides. rustc counts lifetime
// *positions*, not distinct names, so `fn f<'a>(x: &'a u32, y: &'a u32) -> &u32` is
// `E0106` — "the signature does not say whether it is borrowed from `x` or `y`" —
// and the written form `-> &'a u32` is the program that says which.
//
// Nothing about the pointee being a plain number makes this a borrow of either
// argument, so a build that answered "some parameter can supply the returned type"
// accepted it and printed `1`.
// ---
fn pick<'a>(x: &'a u32, y: &'a u32) -> &u32 {
    x
}

fn main() {
    let a = 1u32;
    let b = 2u32;
    println!("{}", pick(&a, &b));
}
