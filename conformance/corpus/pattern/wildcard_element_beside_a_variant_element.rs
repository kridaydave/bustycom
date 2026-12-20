// kind = "pass"
// stdout = "b 4\na\nnone\n"
// exit = 0
//
// A wildcard element beside a variant element: the `_` matches its whole column
// and the variant names one value of its own, so the two arms cover the pair
// between them. The wildcard is written in the pattern and names nothing, so it
// has to be read as covering its column rather than as a column no arm names.
// ---
enum E { A, B(u8) }
fn describe(o: Option<(E, u8)>) -> String {
    match o {
        Some((E::A, _)) => "a".to_owned(),
        Some((E::B(v), _)) => format!("b {v}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some((E::B(4), 9))));
    println!("{}", describe(Some((E::A, 9))));
    println!("{}", describe(None));
}
