// kind = "pass"
// stdout = "true false true\ntrue true true\ntrue false true\ntrue false\n"
// exit = 0
//
// `#[derive(PartialOrd)]` and `#[derive(Ord)]` over an owning `String` field:
// rustc's order on two texts is lexicographic over their bytes, and a prefix is
// the lesser of the two — so `"ab" < "abc"` and `"ab" < "b"`, while `"b"` against
// `"ab"` is greater. The first line is the pair a length-first or a
// length-never comparison gets wrong: `"ab"` is shorter *and* lesser than
// `"abc"`, but `"b"` is longer than `"ab"` and still greater.
//
// The second field is read only when the texts agree, which line three pins
// (`a` against `a` with `n` of 1 and 2), and line two pins the ties the derive
// writes from `lt`: `le`, `gt` and `ge` are answering the same walk.
// ---
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    text: String,
    n: u64,
}

fn k(text: &str, n: u64) -> Key {
    Key { text: String::from(text), n }
}

fn main() {
    let ab = k("ab", 0);
    let abc = k("abc", 0);
    let b = k("b", 0);
    println!("{} {} {}", ab < b, b < ab, ab < abc);
    println!("{} {} {}", ab <= abc, abc > ab, ab >= ab);
    let one = k("a", 1);
    let two = k("a", 2);
    println!("{} {} {}", one < two, two < one, one <= one);
    let empty = k("", 0);
    println!("{} {}", empty < one, one < empty);
}
