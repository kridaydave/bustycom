// kind = "pass"
// stdout = "true false true true\ntrue false true\ntrue true false\nfalse true true\ntrue true true\ntrue true\ntrue true\n"
// exit = 0
//
// `Option<T>` orders by tag and then by payload — rustc's `PartialOrd for
// Option<T>`, which rustc derives from the declaration order of `None` before
// `Some`: every `None` is below every `Some`, two `Some`s are their payloads'
// order, and two `None`s are equal. clap and serde read this through sorted
// collections of optionals, and it was `E0277: binary operation `<` cannot be
// applied to type `Option<u8>`` before this case existed.
//
// The three values per shape differ only in the compared field: `Some(1)` against
// `Some(2)`, against its own value, and against the empty side. Where the empty
// side stands on the left is printed too, because that is the shape a guard on one
// operand's type answered wrongly: an equality of a bare `None` against an `Option`
// was refused on one side of the operator and accepted on the other.
// ---
fn main() {
    let low = Some(1u8);
    let high = Some(2u8);
    let same = Some(1u8);
    println!("{} {} {} {}", low < high, high < low, low <= same, low >= same);
    let none: Option<u8> = None;
    println!("{} {} {}", none < low, low < none, none <= none);
    println!("{} {} {}", None < low, low > None, low <= None);
    let word = Some("pear");
    let fruit = Some("apple");
    println!("{} {} {}", word < fruit, fruit < word, word >= fruit);
    let small = Some(1.5f64);
    let large = Some(2.5f64);
    println!("{} {} {}", small < large, large > small, small <= small);
    let c = Some('b');
    let d = Some('a');
    println!("{} {}", c > d, d < c);
    let b = Some(true);
    let f = Some(false);
    println!("{} {}", b > f, f < b);
}
