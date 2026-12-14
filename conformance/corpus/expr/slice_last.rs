// kind = "pass"
// stdout = "Some(6)\nSome(6) Some(6)\nSome(6)\nNone\nNone None\nSome(600)\n"
// exit = 0
// ---
// `last` on an array, a slice, a subslice and a `Vec`, and the empty sequence's
// `None`. The last index is the length minus one, which is why an empty sequence
// reads `None` rather than an element: master had no slice `last` at all, and a
// `Vec`'s answered `Option<T>` out of the iterator chain instead of rustc's
// `Option<&T>`.
fn main() {
    let nums = [4i64, 5, 6];
    println!("{:?}", nums.last());
    let view: &[i64] = &nums;
    println!("{:?} {:?}", view.last(), view[1..].last());
    let owned = vec![4u32, 5, 6];
    println!("{:?}", owned.last());
    let none: Vec<i64> = Vec::new();
    println!("{:?}", none.last());
    let empty: &[i64] = none.as_slice();
    println!("{:?} {:?}", empty.last(), empty.first());
    let x: Option<&i64> = view.last();
    println!("{:?}", x.map(|v| *v * 100));
}
