// kind = "pass"
// stdout = "None\nNone\nNone\nNone\nNone\n"
// exit = 0
//
// A `NaN` is unordered against everything, including itself, so every one of these
// is rustc's `None` and not an ordering: the scalar and the slice, each direction,
// and an array's `partial_cmp` — which reads a *different* lowering from the
// slice's (an unrolled element walk against the kernel) and is the one that
// answered `Some(Greater)` here while the slice answered `None`. A build that
// compared a float's bytes instead of its value reads a `NaN` as above every
// number and prints the ordering in place of the `None`.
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
