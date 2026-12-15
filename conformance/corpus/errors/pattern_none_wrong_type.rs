// kind = "error"
// code = "E0308"
//
// `None` against a `u8`: every module has the prelude's unit variant in scope, and
// rustc reads the arm as that variant rather than a binding, so the pattern's type
// is an option where the scrutinee's is a `u8`. Read as a binding it was a catch-all
// arm that silently took every value.
// ---
fn main() {
    let n: u8 = 7;
    match n {
        None => println!("none"),
        _ => println!("{}", n),
    }
}
