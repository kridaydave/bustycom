// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
//
// A closure parameter written bare, settled by the body's own call: `confirm` takes
// a `u8`, so `b` is a `u8` before the closure is ever used. This build asked for the
// annotation at the parameter list until now, because a parameter's type was taken
// only from the call site's expected `FnSig` — and a closure that is written,
// settled and called has no expected `FnSig` at all.
//
// The second print is what makes the case a test of the *type* and not only of the
// compilation: a `b` guessed as `i32` would still compare against `confirm`'s
// argument through a coercion in a narrower build, and would answer `false` here.
// ---
fn confirm(b: u8) -> bool {
    b == 3
}

fn main() {
    let settled = |b| confirm(b);
    println!("{}", settled(3));
    println!("{}", settled(4));
}
