// kind = "pass"
// stdout = "f\nt\n"
// exit = 0
//
// `match &t { &false, &true }` over a borrowed `bool`: the two arms name the value
// behind the borrow, so between them they cover it and no wildcard is needed. Read
// as arms over the reference the exhaustiveness walk saw no `bool` covered and
// answered `E0004 non-exhaustive` for a program rustc accepts.
// ---
fn main() {
    let t = false;
    match &t { &false => println!("f"), &true => println!("t") }
    let u = true;
    match &u { &false => println!("f"), &true => println!("t") }
}
