// kind = "pass"
// stdout = "10\n120\n7\n[1, 4, 9, 16]\n3\n0\n1\n33\n"
// exit = 0
//
// The same names on a range whose binding writes no type at all. `let one = 1..5;`
// leaves the element an open integer here, and rustc settles it from the call —
// `one.sum::<i64>()` walks `i64` — or on the `{integer}` fallback where nothing
// settles it (`sized.count()` counts the `i32` range).
//
// The element has to survive the binding for the second of those to be right: a
// range read as `Range<{integer}>` answers `count` and `product` only once the
// open element is settled, and the endpoints a range built from two locals holds
// are the ones the walk reads, so `start..stop` is the same shape as `10..13`.
// ---
fn main() {
    let one = 1..5;
    println!("{}", one.sum::<i64>());
    let many = 1..6;
    println!("{}", many.product::<i64>());
    let sized = 2..9;
    println!("{}", sized.count());
    let doubled = 1..5;
    let squares: Vec<i64> = doubled.map(|n| n * n).collect();
    println!("{:?}", squares);
    let walked = 3..6;
    println!("{}", walked.into_iter().count());
    let empty = 4..4;
    println!("{}", empty.count());
    let nothing = 4..4;
    println!("{}", nothing.product::<i64>());
    let start = 10;
    let stop = 13;
    let built = start..stop;
    println!("{}", built.sum::<i32>());
}
