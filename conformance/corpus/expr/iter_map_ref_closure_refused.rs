// kind = "refuse"
// code = "BUSTY002"
// stdout = "6\n"
// exit = 0
//
// A `map` whose closure answers a reference: rustc's `Sum<&i64> for i64` takes
// this chain, and this build has no element that holds a borrow. Holding the
// pointee instead would retype the collection under the caller — `&i64` in,
// `i64` out — so the surface is refused by name rather than silently respelled.
// ---
struct P {
    x: i64,
}

fn main() {
    let v = vec![P { x: 1 }, P { x: 2 }, P { x: 3 }];
    let total: i64 = v.iter().map(|p| &p.x).sum();
    println!("{}", total);
}
