// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// An opaque `impl FnOnce` return type: the hidden type is the closure the
// tail answers, settled against the written signature when the body is
// checked, and the caller calls it through that settlement.
// ---
fn make() -> impl FnOnce() -> i64 {
    || 5
}

fn main() {
    let f = make();
    println!("{}", f());
}
