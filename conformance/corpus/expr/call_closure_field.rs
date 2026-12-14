// kind = "pass"
// stdout = "cell 7\n42\n"
// exit = 0
//
// The other two things a value callee can be: a closure held in a generic field,
// called through the field and then dropped with the String it captured, and a
// function pointer copied into a local and called through the copy. Both are the
// same lowering — read the callee as a value, call it at the signature it has —
// and the drop matters: the field's closure owns the `String`, so the call must
// borrow the field rather than take it.
// ---
struct Wrapper<F> {
    body: F,
}

fn main() {
    let name = String::from("cell");
    let w = Wrapper { body: move |n: i64| println!("{name} {n}") };
    (w.body)(7);
    let twice: fn(i64) -> i64 = |x| x * 2;
    let f = twice;
    println!("{}", (f)(21));
}
