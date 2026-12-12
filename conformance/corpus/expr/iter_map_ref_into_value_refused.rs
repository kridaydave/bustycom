// kind = "error"
// code = "E0277"
//
// A chain whose closure answers a reference hands rustc `&i64` items, and
// `Vec<i64>: FromIterator<&i64>` does not hold, so collecting into the value's
// own type is E0277. This build carries the value as the item; without the guard
// it compiled a `Vec<i64>` out of `&i64` items, which is a different program from
// the one written.
// ---
struct P {
    x: i64,
}

fn main() {
    let v = vec![P { x: 1 }, P { x: 2 }];
    let d: Vec<i64> = v.iter().map(|p| &p.x).collect();
    println!("{}", d.len());
}
