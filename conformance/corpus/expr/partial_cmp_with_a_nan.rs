// kind = "pass"
// stdout = "None\nNone\nNone\nNone\nNone\n"
// exit = 0
//
// A `NaN` is unordered against everything, including itself, so every one of these
// is rustc's `None` and not an ordering: the scalar and the slice, each direction,
// and an array's `partial_cmp`. The array is here because it reads a *different*
// lowering from the slice — an unrolled element walk whose `>` is `!(a <= b)`,
// against the kernel's own unordered sign — so the two can answer the same pair
// differently, and the array's is the side that returns `Some(Greater)` when it
// takes its "greater" question from `>` (the operator defect filed as TBE-453). A
// build that compared a float's bytes instead of its value reads a `NaN` as above
// every number and prints the ordering in place of the `None`.
// ---
fn main() {
    println!("{:?}", f64::NAN.partial_cmp(&1.0));
    println!("{:?}", 1.0f64.partial_cmp(&f64::NAN));
    println!("{:?}", f64::NAN.partial_cmp(&f64::NAN));
    let a: [f64; 1] = [f64::NAN];
    let b: [f64; 1] = [1.0];
    println!("{:?}", (&a[..]).partial_cmp(&b[..]));
    println!("{:?}", [f64::NAN].partial_cmp(&[1.0]));
}
