// kind = "pass"
// stdout = "a 7 false\nb 2 7 true\nnone\n"
// exit = 0
//
// The product one container in: the payload is a tuple whose first element is
// itself a tuple of variants. No single arm covers the inner tuple, and the two
// arms together cover it, which is a question the walk can only answer by
// splitting the single-constructor column and multiplying what is inside.
// ---
enum E { A, B(u8) }
fn describe(o: Option<((E, u8), bool)>) -> String {
    match o {
        Some(((E::A, x), f)) => format!("a {x} {f}"),
        Some(((E::B(v), x), f)) => format!("b {v} {x} {f}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some(((E::A, 7), false))));
    println!("{}", describe(Some(((E::B(2), 7), true))));
    println!("{}", describe(None));
}
