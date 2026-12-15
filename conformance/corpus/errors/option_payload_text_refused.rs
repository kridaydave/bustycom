// kind = "refuse"
// code = "BUSTY002"
// stdout = "true\n"
// exit = 0
//
// An option of text compares only through the payload comparisons this build has —
// a number, `bool`, `char`, a float, a tuple or an array that copies nothing — and a
// `String` payload is not one of them. The admission predicate that lets a bare
// `None` settle against the other side is a question about the *pair*; a pair it
// admits and the lowering cannot answer is refused by name here, with the reason on
// the refusal, rather than panicking as the first draft did when the predicate was
// widened and the lowering was not.
// ---
fn main() {
    let a = Some(String::from("a"));
    let b = Some(String::from("b"));
    println!("{}", a < b);
}
