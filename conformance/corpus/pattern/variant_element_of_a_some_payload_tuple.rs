// kind = "pass"
// stdout = "b 4 9\na 9\nnone\n"
// exit = 0
//
// A tuple inside a `Some` payload whose *element* is a variant pattern: the
// product is over the tuple's columns, and an element that binds matches its
// column whole. Read as nothing rather than as the sum of the declared variants,
// the two arms left the `Some` tag uncovered and this match was `E0004` on a
// program rustc builds.
// ---
enum E { A, B(u8) }
fn describe(o: Option<(E, u8)>) -> String {
    match o {
        Some((E::A, x)) => format!("a {x}"),
        Some((E::B(v), x)) => format!("b {v} {x}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some((E::B(4), 9))));
    println!("{}", describe(Some((E::A, 9))));
    println!("{}", describe(None));
}
