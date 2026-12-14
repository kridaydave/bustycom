// `fold` over a receiver that is a temporary rather than a place: the chain this
// build lowers reads its source where the expression wrote it, so an array
// literal and a vector built in place both fold with no binding in between —
// which is the question `refusals/iterator_fold_not_a_place.rs` asked while the
// adapter was missing.
//
// Every closure here is legal in rustc's `Iterator` too: an item is a copy in
// this build and a reference there, and `Add<&T> for T` is defined for that.
fn main() {
    let total = [1u8, 2, 3].iter().fold(0u8, |acc, x| acc + x);
    println!("{}", total);

    let sum = vec![4i64, 5, 6].iter().fold(0i64, |acc, x| acc + x);
    println!("{}", sum);

    let built = [1i64, 2, 3, 4].into_iter().filter(|x| x % 2 == 0).fold(0i64, |a, x| a * 10 + x);
    println!("{}", built);
}
