// `Iterator::fold` on a receiver that is not a place: the adapter chain this
// build lowers is over places, and `[1, 2, 3].iter()` is a temporary.
fn main() {
    let total = [1u8, 2, 3].iter().fold(0u8, |acc, x| acc.wrapping_add(*x));
    println!("{}", total);
}
