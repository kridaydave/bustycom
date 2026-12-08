// A `Vec` method `std` has and this build does not: refused by name under
// `BUSTY002`, because `E0599` would say no such method exists on `Vec`.
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    println!("{}", v.is_empty());
}
