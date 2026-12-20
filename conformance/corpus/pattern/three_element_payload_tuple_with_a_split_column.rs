// kind = "pass"
// stdout = "bt 4 9\nbf 4 9\na 9 true\nnone\n"
// exit = 0
//
// Three payload columns, one of them a variant pattern and one a `bool` the arms
// split: every combination of the two nameable columns is an arm's, and the
// element that binds matches its column whole.
// ---
enum E { A, B(u8) }
fn describe(o: Option<(E, u8, bool)>) -> String {
    match o {
        Some((E::A, x, f)) => format!("a {x} {f}"),
        Some((E::B(v), x, true)) => format!("bt {v} {x}"),
        Some((E::B(v), x, false)) => format!("bf {v} {x}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some((E::B(4), 9, true))));
    println!("{}", describe(Some((E::B(4), 9, false))));
    println!("{}", describe(Some((E::A, 9, true))));
    println!("{}", describe(None));
}
