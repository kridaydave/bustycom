// kind = "error"
// code = "E0005"
//
// A `let` head naming `None`, annotated and with no initialiser: there is no value to
// match, and the head is still a refutable pattern over the annotation, so rustc's
// `E0005` is the answer. This is the rung of the annotated family that has no
// initialiser to reach the pattern path through, which is why it is a case of its own.
// ---
fn main() {
    let None: Option<u8>;
    println!("ok");
}
