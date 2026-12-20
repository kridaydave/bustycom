// kind = "pass"
// stdout = "u b 3\nu a\nnone\n"
// exit = 0
//
// A tuple element that is a *unit struct* rather than a variant, beside a
// variant element: `U` is one value of its column and the arms name both of
// `E`'s. The struct column is a product of no fields, so it is covered whole.
// ---
struct U;
enum E { A, B(u8) }
fn describe(o: Option<(U, E)>) -> String {
    match o {
        Some((U, E::A)) => "u a".to_owned(),
        Some((U, E::B(v))) => format!("u b {v}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some((U, E::B(3)))));
    println!("{}", describe(Some((U, E::A))));
    println!("{}", describe(None));
}
