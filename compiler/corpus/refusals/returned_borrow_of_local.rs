// A function that returns a reference may only borrow from a parameter that already
// is one. Here the body borrows a binding it declared, which is a reference into a
// frame that is gone by the time the caller reads it — rustc's E0515 ("cannot return
// value referencing local variable"), and this build's own provenance refusal by
// name.
//
// Written without a type parameter: `fn bad<T>(x: &T) -> &T { &y }` also mismatches
// `&i32` against `&T`, and rustc answers that with E0308, which would put this row's
// claim about *returning a borrow* behind a claim about a generic mismatch.
fn bad() -> &'static i32 {
    static NINE: i32 = 9;
    let y = NINE;
    &y
}

fn main() {
    let r = bad();
    println!("{}", *r);
}
