// kind = "pass"
// stdout = "None None\nSome(2) Some(4)\nSome(4) Some(2)\nNone\nSome(1) Some(5)\n"
// exit = 0
// ---
// A subslice receiver's own bounds: `view[0..0].first()` is `None` and
// `view[5..].first()` is `None`, while a checked read of the underlying slice
// alone would answer the base's first element. The index composes with the
// bounds and the emptiness test is over the subslice's own length.
fn main() {
    let nums = [1i64, 2, 3, 4, 5];
    let view: &[i64] = &nums;
    println!("{:?} {:?}", view[0..0].first(), view[0..0].last());
    println!("{:?} {:?}", view[..2].last(), view[3..].first());
    println!("{:?} {:?}", view[1..=3].last(), view[1..=3].first());
    println!("{:?}", view[5..].first());
    let all = &view[0..5];
    println!("{:?} {:?}", all.first(), all.last());
}
