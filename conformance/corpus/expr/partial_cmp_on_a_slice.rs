// kind = "pass"
// stdout = "Some(Greater)\nSome(Greater)\nSome(Greater)\nSome(Less)\nLess\n"
// exit = 0
//
// `partial_cmp` on a slice of floats: `&[f64] < &[f64]` was answered here (#1417's
// sequence kernel) while the method on the same pair was `E0599`. The last two
// lines are the same walk for a `u8` slice at two lengths — the length decides
// last, so `[1, 2] < [1, 2, 3]` — and `cmp` beside `partial_cmp` on that pair,
// which is `Ord` only where the element is.
// ---
fn main() {
    let a = [3.0f64, 1.0];
    let b = [2.0f64, 1.0];
    println!("{:?}", a.partial_cmp(&b));
    println!("{:?}", (&a[..]).partial_cmp(&b[..]));
    println!("{:?}", a[..].partial_cmp(&b[..]));
    let x: [u8; 2] = [1, 2];
    let y: [u8; 3] = [1, 2, 3];
    println!("{:?}", (&x[..]).partial_cmp(&y[..]));
    println!("{:?}", (&x[..]).cmp(&y[..]));
}
