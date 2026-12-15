// kind = "error"
// code = "E0005"
//
// A `let` head naming `None`, with no `else`: `None` is the prelude's unit variant, not a fresh
// binding, so the head is a refutable pattern and rustc refuses it. The `println!`
// is what made the old reading visible — the statement bound a variable *named*
// `None`, and the program ran on with the option unexamined.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let None = a;
    println!("{:?}", a);
}
