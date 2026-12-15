// kind = "error"
// code = "E0308"
// ---
//
// Reading a reference through makes the pattern's type the pointee, not a licence
// for any literal: `&'a'` names a `char`, and `5` is an integer literal, which is
// rustc's `E0308 expected char, found integer`. This is the guard on the arm that
// accepts `match r { 'x' => … }` over an `&char` — the fix there must not make a
// literal match whatever it is handed.
fn main() {
    let letter = 'a';
    let borrowed = &letter;
    match borrowed {
        5 => println!("five"),
        _ => println!("other"),
    }
}
