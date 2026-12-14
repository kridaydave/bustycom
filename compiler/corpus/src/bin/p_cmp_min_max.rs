use core::cmp::{max, min, Ordering};

// `core::cmp::min` and `core::cmp::max`: the lesser and the greater of two
// values, by `Ord`. Both are generic over `T: Ord` and both are answered from a
// comparison rather than from `Ord::cmp`, so the body never reads a value out of
// its arguments — it borrows both and hands one back.
//
// rustc's tie goes to the *first* argument in both — `min` answers the second
// only when it is strictly less, `max` the second only when the first is
// strictly less — which is a difference a program can observe when the two
// values are equal but not identical, so the equal cases are printed too. The
// three elements per type differ only in the value being compared.
fn main() {
    println!("{} {} {}", min(3u8, 7u8), max(3u8, 7u8), min(7u8, 3u8));
    println!("{} {} {}", min(-4i64, 4i64), max(-4i64, 4i64), max(3i64, 3i64));
    println!("{} {} {}", min(3u128, 3u128), max(2u128, 9u128), min(9u128, 2u128));
    println!("{} {} {}", min('b', 'a'), max('b', 'a'), max('c', 'c'));
    println!("{} {} {}", min("pear", "apple"), max("pear", "apple"), min("same", "same"));
    // The arguments are still usable after the call: the comparison borrowed them.
    let one = 9u32;
    let two = 2u32;
    println!("{}", min(one, two) + one + two);
    // `Ordering` is `Ord` itself, so the shipped functions answer over it.
    println!("{}", min(Ordering::Greater, Ordering::Less) == Ordering::Less);
    println!("{}", max(Ordering::Greater, Ordering::Less) == Ordering::Greater);
    // Both spellings the crates write: the group import above and the path.
    println!("{} {}", core::cmp::max(1u16, 2u16), std::cmp::min(2u16, 1u16));
}
