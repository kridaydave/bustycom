// kind = "pass"
// stdout = "b 9 4\na 9\nnone\n"
// exit = 0
//
// The binding written first and the variant second: the product is over the
// type's positions, not the order the arm writes them in, so the variant's
// covers belong to the second column and the binding to the first.
// ---
enum E { A, B(u8) }
fn describe(o: Option<(u8, E)>) -> String {
    match o {
        Some((x, E::A)) => format!("a {x}"),
        Some((x, E::B(v))) => format!("b {x} {v}"),
        None => "none".to_owned(),
    }
}
fn main() {
    println!("{}", describe(Some((9, E::B(4)))));
    println!("{}", describe(Some((9, E::A))));
    println!("{}", describe(None));
}
