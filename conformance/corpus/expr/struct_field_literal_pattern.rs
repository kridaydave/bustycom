// kind = "pass"
// stdout = "one 2\nother 3\ntail 9\nnested [deep] 4\n"
// exit = 0
//
// A literal in a struct field's pattern. `S { a: 1, b }` tests `a` where the field
// sits and binds `b`, and this build refused every field whose pattern was not a
// name or a `_` — `let nested = Vec::new()` and a refusal by hand — while the
// `VariantField` shape it already ran for an enum's fields answered exactly this.
//
// The rows that tell a right answer from a "the first arm always takes": one value
// with `a: 1` and one with `a: 2`, both printed through the arm that names them, and
// the struct one level under a `Some` whose own field names nothing.
// ---
struct S {
    a: i32,
    b: i32,
}

struct P {
    inner: (String, i32),
}

fn main() {
    let first = S { a: 1, b: 2 };
    match first {
        S { a: 1, b } => println!("one {}", b),
        S { a: _, b } => println!("other {}", b),
    }
    let second = S { a: 2, b: 3 };
    match second {
        S { a: 1, b } => println!("one {}", b),
        S { a: _, b } => println!("other {}", b),
    }
    let wrapped = S { a: 9, b: 9 };
    match wrapped {
        S { a: _, b } => println!("tail {}", b),
    }
    let pair = P { inner: (String::from("deep"), 4) };
    match pair {
        P { inner: (s, 3) } => println!("three [{}]", s),
        P { inner: (s, n) } => println!("nested [{}] {}", s, n),
    }
}
