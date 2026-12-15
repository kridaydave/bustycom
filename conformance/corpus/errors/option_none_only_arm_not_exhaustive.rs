// kind = "error"
// code = "E0004"
//
// TLDR: a sole `None` arm does not cover an `Option<&u8>`, and the checker must
// say so rather than read `None` as a binding that covers everything.
//
// The exhaustiveness walk and the binding walk are two questions about one
// pattern, and the reported defect made them disagree: a bare `None` over the
// one-word `OptRef` was a catch-all to the binder, so this arm looked exhaustive
// and the `Some` value fell through the match. rustc's answer is the diagnostic.
// ---
fn main() {
    let seven: u8 = 7;
    let a: Option<&u8> = Some(&seven);
    match a {
        None => println!("none"),
    }
}
