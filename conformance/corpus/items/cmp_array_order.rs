// kind = "pass"
// stdout = "true true true true\ntrue true true\ntrue true true\ntrue true true true\ntrue false true true\ntrue false true true\n"
// exit = 0
//
// An array's comparison is rustc's builtin `PartialEq`/`PartialOrd` for `[A; N]`:
// the same lexicographic walk a tuple does, over a count the type knows. Before
// this, an order between two arrays was `E0277: binary operation` over the array
// type and equality was the same refusal — an elementwise comparison a crate
// writes to compare two hashes or two 32-byte keys.
//
// The first three lines put the deciding position at the first, second and third
// element with the rest equal, so an order that read the positions backwards, or
// compared only one of them, prints a different answer. The fourth line is the
// length-one array and the fifth the empty one: a `[u8; 0]` pair is equal and has
// no below-relation, which is where an unroll that never runs would hide an
// off-by-one — the empty array is spelled `[0u8; 0]` because the bare `[]` literal
// is a separate gap.
//
// Two arrays of different lengths do not compare at all, because they are two
// types, and `errors/array_compare_mismatched_length` pins that it stays rustc's
// `E0277`.
// ---
fn main() {
    let a = [1u8, 2u8, 3u8];
    let first = [2u8, 0u8, 0u8];
    let second = [1u8, 3u8, 0u8];
    let third = [1u8, 2u8, 4u8];
    println!("{} {} {} {}", a < first, a < second, a < third, a == a);
    println!("{} {} {}", first > a, second > a, third > a);
    println!("{} {} {}", a <= a, a >= a, a != third);
    let one = [5u8];
    let two = [6u8];
    println!("{} {} {} {}", one < two, two > one, one == one, two >= one);
    let empty = [0u8; 0];
    let empty2 = [0u8; 0];
    println!("{} {} {} {}", empty == empty2, empty < empty2, empty <= empty2, empty >= empty2);
    let x = [1.5f64, 2.5];
    let y = [1.5f64, 2.6];
    let cb = [true, false];
    let cc = [true, true];
    let ch1 = ['a', 'b'];
    let ch2 = ['a', 'c'];
    println!("{} {} {} {}", x < y, y < x, cb < cc, ch1 < ch2);
}
