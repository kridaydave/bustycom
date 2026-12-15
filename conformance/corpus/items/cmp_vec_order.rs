// kind = "pass"
// stdout = "true true true\ntrue true true\ntrue true true\ntrue true\nfalse true\nfalse true\ntrue true\ntrue true\ntrue true\ntrue false\ntrue true false\nfalse false true\ntrue false\n"
// exit = 0
//
// A vector's order is rustc's lexicographic `Ord for [T]`: the elements are
// compared until one differs, and a buffer that ran out first is the lesser one —
// so the **length decides last, not first**. It was
// `E0277: binary operation `<` cannot be applied to type `Vec<u8>`` before this;
// the equality half of the same kernel existed and the order did not.
//
// The first three lines put the deciding element first, second and third with the
// rest equal, so an order that read positions backwards or compared only one
// prints a different answer. Lines four to six are the shapes a length-first walk
// gets wrong: a shared prefix with the shorter first, a first difference that
// beats the length (`[1, 3]` against `[1, 2, 3]` is *greater*), and `[9]` against
// `[1, 0]`, where the longer vector is the smaller one.
//
// Then one line per element kind the kernel has — `i32`, text as `&str`, text as
// `String`, the empty pair, and `f64`, where a `NaN` has no order at all and all
// four operators answer false (`Vec<f64>` is `PartialOrd`, not `Ord`).
// ---
fn main() {
    let base = vec![1u8, 2u8, 3u8];
    let first = vec![2u8, 0u8, 0u8];
    let second = vec![1u8, 3u8, 0u8];
    let third = vec![1u8, 2u8, 4u8];
    println!("{} {} {}", base < first, base < second, base < third);
    println!("{} {} {}", first > base, second > base, third > base);
    println!("{} {} {}", base <= base, base >= base, base != third);
    println!("{} {}", vec![1u8, 2u8] < vec![1u8, 2u8, 3u8], vec![1u8, 2u8, 3u8] > vec![1u8, 2u8]);
    println!("{} {}", vec![1u8, 3u8] < vec![1u8, 2u8, 3u8], vec![1u8, 3u8] > vec![1u8, 2u8, 3u8]);
    println!("{} {}", vec![9u8] < vec![1u8, 0u8], vec![9u8] > vec![1u8, 0u8]);
    println!("{} {}", vec![1u8] < vec![1u8, 0u8], vec![1u8, 0u8] > vec![1u8]);
    println!("{} {}", vec![1i32, 2i32] < vec![1i32, 3i32], vec![2i32] > vec![1i32, 9i32]);
    println!("{} {}", vec!["ab"] < vec!["abc"], vec!["b"] > vec!["abc"]);
    let owned = vec![String::from("ab")];
    let longer = vec![String::from("abc")];
    println!("{} {}", owned < longer, owned == longer);
    let empty: Vec<u8> = Vec::new();
    let also: Vec<u8> = Vec::new();
    println!("{} {} {}", empty == also, empty <= also, empty < also);
    let nan = f64::NAN;
    println!("{} {} {}", vec![nan] < vec![1.0f64], vec![nan] > vec![1.0f64], vec![1.0f64] <= vec![1.0f64]);
    println!("{} {}", vec![1u8, 2u8] == vec![1u8, 2u8], vec![1u8, 2u8] == vec![1u8, 3u8]);
}
