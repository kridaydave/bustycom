// kind = "error"
// code = "E0109"
//
// A turbofish on a *called* binding: `f::<i64>(21)` where `f` is a `fn` pointer.
// rustc's answer is the same E0109, one sentence about the program; this build
// used to answer with a sentence about its own surface instead.
// ---
fn wide(x: i64) -> i64 {
    x * 2
}

fn main() {
    let f: fn(i64) -> i64 = wide;
    println!("{}", f::<i64>(21));
}
