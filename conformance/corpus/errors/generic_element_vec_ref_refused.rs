// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a type parameter inferred from a vector, slice or array element"
// ---
//
// A reference to a vector whose element is the parameter: `fn take<T>(v: &Vec<T>)`
// called as `take(&v)`. rustc settles `T = u8` through the reference's own
// arguments, and this build does not — the element is still open at the check. On
// `64b1f398` that surfaces as a type error naming an internal generic, `E0308
// mismatched types: expected `&Vec<{generic}>`, found `&Vec<u8>``; the recursive
// walk recognises the open element and names the surface instead.
//
// The `stdout` and `exit` lines are what rustc does with this program.
fn take<T>(v: &Vec<T>) -> usize {
    v.len()
}

fn main() {
    let v = vec![1u8, 2u8];
    println!("{}", take(&v));
}
