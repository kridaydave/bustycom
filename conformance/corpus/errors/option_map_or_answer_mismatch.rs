// kind = "error"
// code = "E0308"
//
// `map_or`'s two arms answer one type: the default names it, and the closure has
// to return it. Here the default is a `u8` and the closure answers a `u32`, which
// rustc refuses on the closure's body with `E0308`. A `map_or` that took its answer
// type from the closure instead would accept this and print a `u8` widened where the
// program asked for a `u32`.
// ---
fn main() {
    let o: Option<u32> = Some(1);
    println!("{}", o.map_or(1u8, |v| v));
}
