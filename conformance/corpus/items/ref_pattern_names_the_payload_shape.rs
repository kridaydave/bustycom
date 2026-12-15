// kind = "pass"
// stdout = "some\nthree\nf\n"
// exit = 0
//
// `&Some(_)` and `&Some(3)` over a borrowed `Option<u8>`, and `match &t` over a
// borrowed `bool` with no wildcard: the arms name the pointee, so the arms between
// them cover it. Read as patterns over the reference, the first two were `E0308
// expected a reference, found Option<u8>` and the third `E0004 non-exhaustive`,
// both for programs rustc accepts.
// ---
fn main() {
    let o: Option<u8> = Some(3);
    let r = &o;
    match r { &Some(_) => println!("some"), &None => println!("none") }
    match r { &Some(3) => println!("three"), _ => println!("other") }
    let t = false;
    match &t { &false => println!("f"), &true => println!("t") }
}
