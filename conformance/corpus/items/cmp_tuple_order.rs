// kind = "pass"
// stdout = "true false false\ntrue false true\ntrue false true\ntrue true false false\ntrue false false\ntrue false true\n"
// exit = 0
//
// A tuple's order is rustc's `PartialOrd`: lexicographic over the fields in
// declaration order, so the first field that differs decides and a tie on it
// defers to the next one. The less-than-or-equal operator is that order plus
// equality, and greater-than asks the fields' own greater-than rather than
// negating the other walk — the two are the same answer only where the fields are
// totally ordered, which is what `cmp_tuple_partial_order_nan` pins for a float.
// Each shape below carries three
// tuples that differ in exactly one field — the third, the first, the second,
// none — so an order that read the fields backwards, or compared only the last
// one, prints a different answer.
// The last two lines are the two shapes an enumeration of fields would miss: a
// `&str` element that orders by its bytes and a *nested* tuple that orders as an
// element of its parent.
// ---
fn main() {
    let a = (1u8, 2u8, 3u8);
    let b = (1u8, 2u8, 4u8);
    let c = (1u8, 2u8, 2u8);
    println!("{} {} {}", a < b, a > b, b <= c);
    let a = (1u8, 2u8, 3u8);
    let b = (2u8, 0u8, 0u8);
    let c = (0u8, 9u8, 9u8);
    println!("{} {} {}", a < b, a > b, b > c);
    let a = (1u8, 2u8, 3u8);
    let b = (1u8, 3u8, 0u8);
    let c = (1u8, 1u8, 9u8);
    println!("{} {} {}", a < b, a > b, b >= c);
    let a = (1u8, 2u8, 3u8);
    let same = (1u8, 2u8, 3u8);
    println!("{} {} {} {}", a <= same, a >= same, a < same, a > same);
    let a = ("ab", 9u8);
    let b = ("abc", 0u8);
    let c = ("aa", 0u8);
    println!("{} {} {}", a < b, a > b, b < c);
    let a = (1u8, (2u8, 3u8), 4u8);
    let b = (1u8, (2u8, 4u8), 0u8);
    let c = (1u8, (2u8, 3u8), 5u8);
    println!("{} {} {}", a < b, b < c, a < c);
}
