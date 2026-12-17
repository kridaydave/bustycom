// kind = "error"
// code = "E0308"
//
// A non-capturing closure coerces into a function pointer only where its written
// parameter types are the pointer's. `fn(u8) -> u8` does not take a `|x: i32|`
// closure: admitting it laid the shim out for `i32` while every caller passed a
// `u8`, and the answer was read at the wrong width.
// ---
fn main() {
    let f: fn(u8) -> u8 = |x: i32| x as u8;
    println!("{}", f(1));
}
