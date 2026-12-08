// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A diverging expression takes the type its position asks for, and `!` only where
// the position has no type of its own: an annotated binding of a loop is the
// annotated type, so the code after it still types. The closure form is the same
// rule seen from the other side. The body that cannot finish is never called, so
// the program still exits.
// ---
fn unreachable_body() {
    let never: i32 = loop {};
    let also: i32 = if true {
        return;
    } else {
        return;
    };
    println!("{}", never + also);
}

fn main() {
    let f = || loop {};
    println!("{}", 4);
    let never_called = f;
    let _unused = never_called;
}
