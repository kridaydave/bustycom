// A tuple's order is rustc's `PartialOrd`: lexicographic over the fields in
// declaration order, so the first field that differs decides and a tie on it
// defers to the next. `<=` is that order plus equality and `>` is its negation,
// which is what rustc derives the four operators from.
//
// Every line below leaves exactly one field different, and the deciding field
// moves from the first to the last, so an order that read the fields backwards
// or compared only the last one prints a different answer here.
fn main() {
    let base = (1u8, 2u8, 3u8);
    // The first field decides.
    println!("{} {}", base < (2u8, 0u8, 0u8), base > (0u8, 9u8, 9u8));
    // The second: the first is equal.
    println!("{} {}", base < (1u8, 3u8, 0u8), base > (1u8, 1u8, 9u8));
    // The third: the first two are equal.
    println!("{} {}", base < (1u8, 2u8, 4u8), base > (1u8, 2u8, 2u8));
    // Equal throughout: the order is a tie and `<=`/`>=` are true.
    let same = (1u8, 2u8, 3u8);
    println!("{} {} {} {}", base < same, base <= same, base > same, base >= same);
    println!("{} {}", base == same, base != same);
    // A nested tuple is an element of its parent's order.
    let inner = (1u8, (2u8, 3u8), 4u8);
    println!("{} {}", inner < (1u8, (2u8, 4u8), 0u8), inner < (1u8, (2u8, 3u8), 5u8));
    // A `&str` field orders by its bytes, which is what `str`'s own `Ord` says.
    let word = ("ab", 9u8);
    println!("{} {}", word < ("abc", 0u8), word > ("aa", 0u8));
    // The order of a value read through a binding is the same as of the literal.
    let a = (5i64, 'b');
    let b = (5i64, 'c');
    println!("{} {}", a < b, b <= a);
}
