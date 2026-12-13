// kind = "error"
// code = "E0277"
//
// A narrowing conversion is not one of rustc's `From` impls: `u32: From<u64>` does
// not hold, because a `u64` above `u32::MAX` has no `u32`, and the library spells
// that conversion as `TryFrom`. The build answers the lossless pairs only, so this
// call fails its bound the way rustc's does — the case keeps the geometric rule
// from being widened into "any integer converts to any integer".
// ---
fn narrow<T: From<u64>>(x: T) -> T {
    x
}

fn main() {
    println!("{}", narrow(1u32));
}
